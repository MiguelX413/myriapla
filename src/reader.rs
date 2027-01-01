//! What is open and how it is laid out, independent of the interface and of how
//! texts are fetched.
//!
//! After any change, take [`Reader::requests`], fetch them, hand each response to
//! [`Reader::receive`], and show [`Reader::page`].

use crate::align::{Row, align};
use crate::arrangement::{self, Arrangement};
use crate::book::Book;
use crate::library::{
    Contents, Document, Edition, Location, Numbering, Request, ResponseError, Verse,
};
use crate::reference::Label;
use std::collections::HashMap;
use std::sync::Arc;

/// A line in the list of books.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub name: &'static str,
    /// How many divisions it is inside.
    pub depth: usize,
    /// What the line opens. Empty for the name of a division.
    pub books: &'static [Book],
    /// Books whose chapters come after those, as in
    /// [`Entry`](arrangement::Entry::continued_by).
    pub continued_by: &'static [Book],
}

/// Everything in an arrangement, in order, followed by the remaining books.
#[must_use]
pub fn book_list(arrangement: Arrangement) -> Vec<ListItem> {
    fn add(contents: &arrangement::Contents, depth: usize, list: &mut Vec<ListItem>) {
        match contents {
            arrangement::Contents::Divisions(divisions) => {
                for division in *divisions {
                    list.push(ListItem {
                        name: division.name,
                        depth,
                        books: &[],
                        continued_by: &[],
                    });
                    add(&division.contents, depth + 1, list);
                }
            }
            arrangement::Contents::Entries(entries) => {
                for entry in *entries {
                    list.push(ListItem {
                        name: entry.name,
                        depth,
                        books: entry.books,
                        continued_by: entry.continued_by,
                    });
                    if entry.books.len() > 1 {
                        list.extend(entry.books.chunks(1).map(|book| ListItem {
                            name: book[0].name(),
                            depth: depth + 1,
                            books: book,
                            continued_by: &[],
                        }));
                    }
                }
            }
            arrangement::Contents::Sequence(parts) => {
                for part in *parts {
                    add(part, depth, list);
                }
            }
        }
    }
    let mut list = Vec::new();
    add(
        &arrangement::Contents::Divisions(arrangement.divisions()),
        0,
        &mut list,
    );
    let others = arrangement.other_books();
    if !others.is_empty() {
        list.push(ListItem {
            name: "Other books",
            depth: 0,
            books: &[],
            continued_by: &[],
        });
        list.extend(
            Book::ALL
                .chunks(1)
                .filter(|book| others.contains(&book[0]))
                .map(|book| ListItem {
                    name: book[0].name(),
                    depth: 1,
                    books: book,
                    continued_by: &[],
                }),
        );
    }
    list
}

#[derive(Clone, Debug)]
enum Loaded<T> {
    Waiting,
    Ready(T),
    Failed(String),
}

/// Something to fetch for the page that is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetch {
    pub location: Location,
    target: Target,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Contents(Arc<Edition>),
    Chapter {
        edition: Arc<Edition>,
        shown: (Book, Label),
        /// What the edition calls it.
        stored: (Book, Label),
    },
}

/// Where an edition is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Hidden,
    /// Interlined with the others in this column.
    Column(usize),
    NewColumn,
}

pub struct Reader {
    arrangement: Arrangement,
    /// Each column has one or more editions, interlined. The first edition of
    /// the first column leads.
    columns: Vec<Vec<Arc<Edition>>>,
    /// The open entry: an edition shows the first of these books that it has.
    open: ListItem,
    chapter: Position,
    /// How many chapters another numbering is ahead of the leading edition, as set
    /// by the reader: -1 if Psalm 50 in Greek goes with 51 in English.
    offsets: HashMap<(Numbering, Book), isize>,
    contents: HashMap<String, Loaded<Contents>>,
    chapters: HashMap<(String, Book, Label), Loaded<Vec<Verse>>>,
}

/// Which chapter of the leading edition is open. The ends are kept as such until
/// the edition's chapters are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Position {
    First,
    At(Label),
    Last,
}

/// What to show.
#[derive(Debug)]
pub struct Page {
    pub name: &'static str,
    /// Whether the open chapter comes from a book that continues the entry.
    pub continued: bool,
    /// Side by side, each with its own scrolling. Verses line up only inside a
    /// panel.
    pub panels: Vec<Panel>,
    /// Editions that are chosen but don't have the open passage.
    pub without: Vec<Arc<Edition>>,
    /// Editions whose list of books is still being fetched.
    pub waiting: Vec<Arc<Edition>>,
    /// Editions whose list of books couldn't be fetched, and why.
    pub failed: Vec<(Arc<Edition>, String)>,
}

#[derive(Debug)]
pub struct Panel {
    pub book: Book,
    /// What the arrangement calls the book here: Psalm 151 can be in "Psalms".
    pub name: &'static str,
    pub chapter: Label,
    /// Every chapter that can be chosen, in the order of the panel's first edition.
    pub chapters: Vec<Label>,
    pub columns: Vec<Column>,
    /// Each has a text for every edition, column after column.
    pub rows: Vec<Row>,
}

#[derive(Debug)]
pub struct Column {
    pub editions: Vec<(Arc<Edition>, Status)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Ready,
    Failed(String),
}

/// The part of a page that an edition belongs to.
#[derive(Clone, PartialEq, Eq)]
struct Place {
    numbering: Numbering,
    book: Book,
    chapter: Label,
}

/// Where an edition belongs, and its column's index.
struct Placed {
    place: Place,
    edition: Arc<Edition>,
    column: usize,
}

impl Reader {
    #[must_use]
    pub fn new(arrangement: Arrangement, columns: Vec<Vec<Arc<Edition>>>) -> Self {
        let open = first_entry(arrangement);
        Self {
            arrangement,
            columns,
            open,
            chapter: Position::First,
            offsets: HashMap::new(),
            contents: HashMap::new(),
            chapters: HashMap::new(),
        }
    }

    #[must_use]
    pub fn arrangement(&self) -> Arrangement {
        self.arrangement
    }

    /// Changes how books are listed. What is open stays open.
    pub fn set_arrangement(&mut self, arrangement: Arrangement) {
        let current = self.current();
        self.arrangement = arrangement;
        let list = book_list(arrangement);
        let same = list.iter().find(|item| item.books == self.open.books);
        // Psalm 151 can be part of Psalms in one arrangement and not in another.
        let holder = current.and_then(|(book, _)| {
            let holds =
                |item: &&ListItem| item.books.contains(&book) || item.continued_by.contains(&book);
            same.filter(holds).or_else(|| {
                list.iter()
                    .find(|item| item.continued_by.contains(&book))
                    .or_else(|| list.iter().find(|item| item.books == [book]))
            })
        });
        if let Some(item) = holder.or(same) {
            self.open = *item;
        }
        if let Some((_, chapter)) = current {
            self.chapter = Position::At(chapter);
        }
    }

    #[must_use]
    pub fn columns(&self) -> &[Vec<Arc<Edition>>] {
        &self.columns
    }

    #[must_use]
    pub fn open(&self) -> ListItem {
        self.open
    }

    /// Opens the first chapter of an entry. Does nothing for a division's name.
    pub fn open_entry(&mut self, item: ListItem) {
        if !item.books.is_empty() {
            self.open = item;
            self.chapter = Position::First;
            self.offsets.clear();
        }
    }

    #[must_use]
    pub fn placement(&self, edition: &Edition) -> Placement {
        self.columns
            .iter()
            .position(|column| column.iter().any(|found| found.id == edition.id))
            .map_or(Placement::Hidden, Placement::Column)
    }

    /// Moves an edition. A column left empty disappears.
    pub fn place(&mut self, edition: &Arc<Edition>, placement: Placement) {
        if self.placement(edition) == placement {
            return;
        }
        for column in &mut self.columns {
            column.retain(|found| found.id != edition.id);
        }
        match placement {
            Placement::Hidden => {}
            Placement::Column(index) if index < self.columns.len() => {
                self.columns[index].push(Arc::clone(edition));
            }
            Placement::Column(_) | Placement::NewColumn => {
                self.columns.push(vec![Arc::clone(edition)]);
            }
        }
        self.columns.retain(|column| !column.is_empty());
    }

    /// Exchanges a column with the one before it.
    pub fn move_column_left(&mut self, index: usize) {
        if index > 0 && index < self.columns.len() {
            self.columns.swap(index - 1, index);
        }
    }

    /// Goes to a chapter in one panel. In the first panel the others follow;
    /// another panel moves alone and keeps its distance from then on.
    pub fn go_to(&mut self, panel: usize, chapter: Label) {
        if panel == 0 || self.continues(chapter) {
            self.chapter = Position::At(chapter);
            return;
        }
        let places = self.places();
        let panels = panels(&places);
        let (Some(first), Some(place)) = (panels.first(), panels.get(panel)) else {
            return;
        };
        let mut offsets = Vec::new();
        for placed in places.iter().filter(|placed| &placed.place == *place) {
            let chapters = self.chapters_of(&placed.edition, place.book);
            if let Some(index) = chapters.iter().position(|found| *found == chapter) {
                offsets.push((
                    (placed.edition.main_numbering(), place.book),
                    index.cast_signed() - nearest(chapters, first.chapter).cast_signed(),
                ));
            }
        }
        self.offsets.extend(offsets);
    }

    /// Goes one chapter on, or to the next entry after the last chapter.
    pub fn next(&mut self) {
        if !self.step(1)
            && let Some(item) = self.neighbour(1)
        {
            self.open_entry(item);
        }
    }

    /// Goes one chapter back, or to the end of the previous entry.
    pub fn previous(&mut self) {
        if !self.step(-1)
            && let Some(item) = self.neighbour(-1)
        {
            self.open_entry(item);
            self.chapter = Position::Last;
        }
    }

    /// Moves within the open entry, if there is a chapter there.
    fn step(&mut self, step: isize) -> bool {
        let sequence = self.sequence();
        let chapter = self
            .current()
            .and_then(|current| sequence.iter().position(|found| *found == current))
            .and_then(|index| index.checked_add_signed(step))
            .and_then(|index| sequence.get(index));
        let Some(&(_, chapter)) = chapter else {
            return false;
        };
        self.chapter = Position::At(chapter);
        true
    }

    /// Every chapter of the open entry with its book: those of the leading edition,
    /// then the continuation from whichever edition has it.
    fn sequence(&self) -> Vec<(Book, Label)> {
        let first_with = |books: &'static [Book]| {
            self.columns
                .iter()
                .flatten()
                .find_map(|edition| self.chapters_of_first(edition, books))
        };
        let continuation = self.open.continued_by.chunks(1).filter_map(first_with);
        first_with(self.open.books)
            .into_iter()
            .chain(continuation)
            .flat_map(|(book, chapters)| chapters.iter().map(move |chapter| (book, *chapter)))
            .collect()
    }

    /// The open chapter, if it is known yet.
    fn current(&self) -> Option<(Book, Label)> {
        let sequence = self.sequence();
        match self.chapter {
            Position::First => sequence.first().copied(),
            Position::Last => sequence.last().copied(),
            Position::At(chapter) => {
                let labels: Vec<_> = sequence.iter().map(|(_, label)| *label).collect();
                sequence.get(nearest(&labels, chapter)).copied()
            }
        }
    }

    /// Whether a chapter of the open entry comes from a book that continues it.
    fn continues(&self, chapter: Label) -> bool {
        self.sequence()
            .iter()
            .any(|(book, label)| *label == chapter && self.open.continued_by.contains(book))
    }

    /// The entry before or after the open one. Single books that also belong to a
    /// larger entry are passed over, since the larger entry includes them.
    fn neighbour(&self, step: isize) -> Option<ListItem> {
        let list = book_list(self.arrangement);
        let open = list.iter().position(|item| item.books == self.open.books)?;
        let mut index = open;
        loop {
            index = index.checked_add_signed(step)?;
            let item = list.get(index)?;
            let inside_entry = list[..index]
                .iter()
                .rev()
                .find(|before| before.depth < item.depth)
                .is_some_and(|before| !before.books.is_empty());
            let holds_open = item.books.len() > 1
                && self.open.books.iter().all(|book| item.books.contains(book));
            if !item.books.is_empty() && !inside_entry && !holds_open {
                return Some(*item);
            }
        }
    }

    fn known_contents(&self, edition: &Edition) -> Option<&Contents> {
        match self.contents.get(&edition.id)? {
            Loaded::Ready(contents) => Some(contents),
            _ => None,
        }
    }

    /// Empty if the edition doesn't have the book or its contents aren't known.
    fn chapters_of(&self, edition: &Edition, book: Book) -> &[Label] {
        self.known_contents(edition)
            .and_then(|contents| contents.chapters(book))
            .unwrap_or_default()
    }

    /// The first of these books that the edition has, with its chapters.
    fn chapters_of_first(&self, edition: &Edition, books: &[Book]) -> Option<(Book, &[Label])> {
        books.iter().find_map(|&book| {
            let chapters = self.chapters_of(edition, book);
            (!chapters.is_empty()).then_some((book, chapters))
        })
    }

    /// The editions that have the open passage, column after column.
    fn places(&self) -> Vec<Placed> {
        let mut places: Vec<Placed> = Vec::new();
        let Some((current_book, current)) = self.current() else {
            return places;
        };
        let continued = self.open.continued_by.contains(&current_book);
        let open = if continued {
            std::slice::from_ref(&current_book)
        } else {
            self.open.books
        };
        for (column, editions) in self.columns.iter().enumerate() {
            for edition in editions {
                let Some((book, chapters)) = self.chapters_of_first(edition, open) else {
                    continue;
                };
                let key = (edition.main_numbering(), book);
                let offset = match places.first() {
                    Some(Placed {
                        place,
                        edition: lead,
                        ..
                    }) if !continued && key != (lead.main_numbering(), place.book) => {
                        self.offsets.get(&key).copied().unwrap_or(0)
                    }
                    _ => 0,
                };
                let index = nearest(chapters, current)
                    .saturating_add_signed(offset)
                    .min(chapters.len() - 1);
                let chapter = chapters[index];
                places.push(Placed {
                    place: Place {
                        numbering: edition.numbering(book, chapter),
                        book,
                        chapter,
                    },
                    edition: Arc::clone(edition),
                    column,
                });
            }
        }
        places
    }

    /// What has to be fetched to show the page. Each thing is returned once, so
    /// call this only to fetch the result.
    pub fn requests(&mut self) -> Vec<Fetch> {
        let mut fetches = Vec::new();
        for edition in self.columns.iter().flatten() {
            if self.contents.contains_key(&edition.id) {
                continue;
            }
            let state = match edition.contents() {
                Request::Ready(contents) => Loaded::Ready(contents),
                Request::Fetch(location) => {
                    fetches.push(Fetch {
                        location,
                        target: Target::Contents(Arc::clone(edition)),
                    });
                    Loaded::Waiting
                }
            };
            self.contents.insert(edition.id.clone(), state);
        }
        // Until it is known which edition leads, the chapter isn't either.
        for edition in self.columns.iter().flatten() {
            match &self.contents[&edition.id] {
                Loaded::Waiting => return fetches,
                // Any edition may have the last chapter.
                Loaded::Ready(_)
                    if self.chapter == Position::Last && !self.open.continued_by.is_empty() => {}
                Loaded::Ready(contents)
                    if (self.open.books.iter()).any(|book| contents.chapters(*book).is_some()) =>
                {
                    break;
                }
                Loaded::Ready(_) | Loaded::Failed(_) => {}
            }
        }
        for Placed { place, edition, .. } in self.places() {
            let key = (edition.id.clone(), place.book, place.chapter);
            if self.chapters.contains_key(&key) {
                continue;
            }
            let Some(contents) = self.known_contents(&edition) else {
                continue;
            };
            let (book, chapter) = contents.stored(place.book, place.chapter);
            let state = match edition.chapter(book, chapter) {
                Ok(location) => {
                    fetches.push(Fetch {
                        location,
                        target: Target::Chapter {
                            edition,
                            shown: (place.book, place.chapter),
                            stored: (book, chapter),
                        },
                    });
                    Loaded::Waiting
                }
                Err(error) => Loaded::Failed(error.to_string()),
            };
            self.chapters.insert(key, state);
        }
        fetches
    }

    /// Takes what a request found, or the reason there is nothing. There may be
    /// more [requests](Self::requests) afterwards.
    pub fn receive(&mut self, fetch: &Fetch, found: Result<Vec<Document>, String>) {
        match &fetch.target {
            Target::Contents(edition) => {
                let contents = load(found, |documents| edition.parse_contents(documents));
                self.contents.insert(edition.id.clone(), contents);
            }
            Target::Chapter {
                edition,
                shown: (book, chapter),
                stored,
            } => {
                let verses = load(found, |documents| {
                    edition.parse_chapter(stored.0, stored.1, documents)
                });
                self.chapters
                    .insert((edition.id.clone(), *book, *chapter), verses);
            }
        }
    }

    /// Forgets failures, so that [`Reader::requests`] asks again.
    pub fn retry(&mut self) {
        self.contents
            .retain(|_, contents| !matches!(contents, Loaded::Failed(_)));
        self.chapters
            .retain(|_, verses| !matches!(verses, Loaded::Failed(_)));
    }

    #[must_use]
    pub fn page(&self) -> Page {
        let places = self.places();
        let mut page = Page {
            name: self.open.name,
            continued: places
                .first()
                .is_some_and(|placed| self.open.continued_by.contains(&placed.place.book)),
            panels: Vec::new(),
            without: Vec::new(),
            waiting: Vec::new(),
            failed: Vec::new(),
        };
        for edition in self.columns.iter().flatten() {
            match self.contents.get(&edition.id) {
                Some(Loaded::Ready(_)) => {
                    if !places.iter().any(|placed| placed.edition.id == edition.id) {
                        page.without.push(Arc::clone(edition));
                    }
                }
                Some(Loaded::Failed(error)) => {
                    page.failed.push((Arc::clone(edition), error.clone()));
                }
                Some(Loaded::Waiting) | None => page.waiting.push(Arc::clone(edition)),
            }
        }
        page.panels = panels(&places)
            .into_iter()
            .map(|place| self.panel(place, &places))
            .collect();
        page
    }

    fn panel(&self, place: &Place, places: &[Placed]) -> Panel {
        let mut columns: Vec<(usize, Column)> = Vec::new();
        let mut texts: Vec<&[Verse]> = Vec::new();
        let continued = self.open.continued_by.contains(&place.book);
        let first_panel = places.first().is_some_and(|first| first.place == *place);
        let mut chapters = Vec::new();
        if first_panel {
            chapters.extend(self.sequence().iter().map(|(_, label)| *label));
        }
        for placed in places.iter().filter(|placed| placed.place == *place) {
            let edition = &placed.edition;
            if chapters.is_empty() {
                let books = [self.open.books, self.open.continued_by];
                chapters = books
                    .iter()
                    .filter_map(|books| self.chapters_of_first(edition, books))
                    .flat_map(|(_, chapters)| chapters.iter().copied())
                    .collect();
            }
            let key = (edition.id.clone(), place.book, place.chapter);
            let (verses, status) = match self.chapters.get(&key) {
                Some(Loaded::Ready(verses)) => (verses.as_slice(), Status::Ready),
                Some(Loaded::Failed(error)) => (&[][..], Status::Failed(error.clone())),
                Some(Loaded::Waiting) | None => (&[][..], Status::Waiting),
            };
            texts.push(verses);
            let shown = (Arc::clone(edition), status);
            match columns.last_mut() {
                Some((last, column)) if *last == placed.column => column.editions.push(shown),
                _ => columns.push((
                    placed.column,
                    Column {
                        editions: vec![shown],
                    },
                )),
            }
        }
        Panel {
            book: place.book,
            name: if continued {
                self.open.name
            } else {
                place.book.name()
            },
            chapter: place.chapter,
            chapters,
            columns: columns.into_iter().map(|(_, column)| column).collect(),
            rows: align(&texts),
        }
    }
}

fn load<T>(
    found: Result<Vec<Document>, String>,
    parse: impl FnOnce(&[Document]) -> Result<T, ResponseError>,
) -> Loaded<T> {
    match found.and_then(|documents| parse(&documents).map_err(|error| error.to_string())) {
        Ok(value) => Loaded::Ready(value),
        Err(error) => Loaded::Failed(error),
    }
}

/// The index of a chapter, or of the closest number if it isn't there.
fn nearest(chapters: &[Label], chapter: Label) -> usize {
    if let Some(index) = chapters.iter().position(|found| *found == chapter) {
        return index;
    }
    let Label::Number(wanted, _) = chapter else {
        return 0;
    };
    chapters
        .iter()
        .enumerate()
        .filter_map(|(index, found)| match found {
            Label::Number(number, _) => Some((number.abs_diff(wanted), index)),
            _ => None,
        })
        .min()
        .map_or(0, |(_, index)| index)
}

/// The distinct places, in order of first appearance.
fn panels(places: &[Placed]) -> Vec<&Place> {
    let mut panels: Vec<&Place> = Vec::new();
    for Placed { place, .. } in places {
        if !panels.contains(&place) {
            panels.push(place);
        }
    }
    panels
}

fn first_entry(arrangement: Arrangement) -> ListItem {
    book_list(arrangement)
        .into_iter()
        .find(|item| !item.books.is_empty())
        .expect("every arrangement has books")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Source;
    use std::path::Path;

    /// The edition that comes with the program, made to read from a service so that
    /// tests can answer for it.
    fn edition(id: &str) -> Arc<Edition> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/editions")
            .join(id);
        let toml = std::fs::read_to_string(folder.join("edition.toml")).unwrap();
        let mut edition = Edition::parse(id, &folder, &toml).unwrap();
        edition.source = match id {
            "jps1917" | "miqra" => Source::Sefaria {
                version: "v".to_owned(),
                language: "x".to_owned(),
            },
            _ => Source::FreeUseBible {
                id: id.to_owned(),
                separate_psalm_titles: false,
            },
        };
        Arc::new(edition)
    }

    fn chapter(number: u16) -> Label {
        Label::Number(number, None)
    }

    fn reader(columns: &[&[&str]]) -> Reader {
        let columns = columns
            .iter()
            .map(|column| column.iter().map(|id| edition(id)).collect())
            .collect();
        Reader::new(Arrangement::Catholic, columns)
    }

    fn open(reader: &mut Reader, name: &str) {
        let list = book_list(reader.arrangement());
        let item = list
            .iter()
            .find(|item| item.name == name && !item.books.is_empty());
        reader.open_entry(*item.unwrap());
    }

    /// Answers every request, with texts of two verses.
    fn load(reader: &mut Reader) {
        loop {
            let fetches = reader.requests();
            if fetches.is_empty() {
                break;
            }
            for fetch in fetches {
                let response = match &fetch.target {
                    Target::Contents(edition) if edition.id.starts_with("brenton") => {
                        r#"{"books": [
                            {"id": "GEN", "firstChapterNumber": 1, "lastChapterNumber": 50},
                            {"id": "PSA", "firstChapterNumber": 1, "lastChapterNumber": 151},
                            {"id": "ESG", "firstChapterNumber": 1, "lastChapterNumber": 10}]}"#
                    }
                    Target::Contents(edition) if edition.id == "sblgnt" => {
                        r#"{"books": [
                            {"id": "JHN", "firstChapterNumber": 1, "lastChapterNumber": 21}]}"#
                    }
                    Target::Contents(_) => {
                        r#"{"books": [
                            {"id": "GEN", "firstChapterNumber": 1, "lastChapterNumber": 50},
                            {"id": "PSA", "firstChapterNumber": 1, "lastChapterNumber": 150},
                            {"id": "ESG", "firstChapterNumber": 10, "lastChapterNumber": 16},
                            {"id": "JHN", "firstChapterNumber": 1, "lastChapterNumber": 21}]}"#
                    }
                    Target::Chapter { edition, .. } => match edition.source {
                        Source::Sefaria { .. } => {
                            r#"{"versions": [{"versionTitle": "v", "text": ["one", "two"]}]}"#
                        }
                        _ => {
                            r#"{"chapter": {"content": [
                                {"type": "verse", "number": 1, "content": ["one"]},
                                {"type": "verse", "number": 2, "content": ["two"]}]}}"#
                        }
                    },
                };
                let document = Document {
                    name: String::new(),
                    text: response.to_owned(),
                };
                reader.receive(&fetch, Ok(vec![document]));
            }
        }
    }

    fn shape(page: &Page) -> Vec<(Label, Vec<Vec<&str>>)> {
        page.panels
            .iter()
            .map(|panel| {
                let columns = panel
                    .columns
                    .iter()
                    .map(|column| {
                        column
                            .editions
                            .iter()
                            .map(|(found, _)| found.id.as_str())
                            .collect()
                    })
                    .collect();
                (panel.chapter, columns)
            })
            .collect()
    }

    #[test]
    fn editions_line_up_only_within_a_numbering() {
        let mut reader = reader(&[&["miqra", "jps1917"], &["kjv"], &["bsb", "sblgnt"]]);
        load(&mut reader);
        let page = reader.page();
        assert_eq!(
            shape(&page),
            [
                (chapter(1), vec![vec!["miqra", "jps1917"]]),
                (chapter(1), vec![vec!["kjv"], vec!["bsb"]])
            ]
        );
        assert_eq!(page.without, [edition("sblgnt")]);
        assert_eq!(page.panels[0].rows.len(), 2);
        assert_eq!(page.panels[0].rows[1].label, Label::Number(2, None));
        assert!(page.panels[0].rows[1].texts.iter().all(Option::is_some));
    }

    #[test]
    fn a_chapter_divided_differently_gets_its_own_panel() {
        let mut reader = reader(&[&["kjv"], &["byzantine"]]);
        open(&mut reader, "John");
        load(&mut reader);
        assert_eq!(reader.page().panels.len(), 2);
        reader.next();
        load(&mut reader);
        assert_eq!(
            shape(&reader.page()),
            [(chapter(2), vec![vec!["kjv"], vec!["byzantine"]])]
        );
    }

    #[test]
    fn another_numbering_keeps_its_distance() {
        let mut reader = reader(&[&["kjv"], &["brenton-greek"], &["brenton-english"]]);
        open(&mut reader, "Psalms");
        load(&mut reader);
        reader.go_to(0, chapter(51));
        reader.go_to(1, chapter(50));
        load(&mut reader);
        let brenton = vec![vec!["brenton-greek"], vec!["brenton-english"]];
        assert_eq!(
            shape(&reader.page()),
            [
                (chapter(51), vec![vec!["kjv"]]),
                (chapter(50), brenton.clone())
            ]
        );
        reader.next();
        load(&mut reader);
        assert_eq!(
            shape(&reader.page()),
            [(chapter(52), vec![vec!["kjv"]]), (chapter(51), brenton)]
        );
        open(&mut reader, "Genesis");
        load(&mut reader);
        assert_eq!(reader.page().panels[1].chapter, chapter(1));
    }

    #[test]
    fn an_entry_opens_the_version_that_each_edition_has() {
        let mut reader = reader(&[&["jps1917"], &["brenton-greek"], &["kjv"]]);
        open(&mut reader, "Esther");
        load(&mut reader);
        let page = reader.page();
        let books: Vec<_> = page
            .panels
            .iter()
            .map(|panel| (panel.book, panel.chapter))
            .collect();
        assert_eq!(
            books,
            [
                (Book::Esther, chapter(1)),
                (Book::GreekEsther, chapter(1)),
                (Book::GreekEsther, chapter(10))
            ]
        );
    }

    #[test]
    fn stepping_past_either_end_changes_book() {
        let mut reader = reader(&[&["jps1917"]]);
        load(&mut reader);
        reader.previous();
        assert_eq!(reader.open().name, "Genesis");
        reader.go_to(0, chapter(50));
        reader.next();
        load(&mut reader);
        assert_eq!(reader.open().name, "Exodus");
        assert_eq!(reader.page().panels[0].chapter, chapter(1));
        reader.previous();
        load(&mut reader);
        assert_eq!(reader.open().name, "Genesis");
        assert_eq!(reader.page().panels[0].chapter, chapter(50));
    }

    #[test]
    fn stepping_crosses_the_groups_of_the_tanakh() {
        let mut reader = reader(&[&["jps1917"]]);
        reader.set_arrangement(Arrangement::Tanakh);
        for (from, chapters, to) in [
            ("Judges", 21, "1 Samuel"),
            ("2 Kings", 25, "Isaiah"),
            ("Ezekiel", 48, "Hosea"),
            ("Malachi", 3, "Psalms"),
            ("Esther", 10, "Daniel"),
            ("Daniel", 12, "Ezra"),
        ] {
            open(&mut reader, from);
            load(&mut reader);
            reader.go_to(0, chapter(chapters));
            reader.next();
            assert_eq!(reader.open().name, to);
            reader.previous();
            assert_eq!(reader.open().name, from);
        }
    }

    #[test]
    fn stepping_passes_over_the_parts_of_an_entry() {
        let mut reader = reader(&[&["jps1917"]]);
        open(&mut reader, "Ezekiel");
        reader.go_to(0, chapter(48));
        load(&mut reader);
        reader.go_to(0, chapter(48));
        reader.next();
        assert_eq!(reader.open().books.len(), 5, "the whole of Daniel");
        load(&mut reader);
        reader.go_to(0, chapter(12));
        reader.next();
        assert_eq!(reader.open().name, "Hosea");
        reader.previous();
        assert_eq!(reader.open().books.len(), 5);
        open(&mut reader, "Susanna");
        load(&mut reader);
        assert!(reader.page().panels.is_empty());
        reader.previous();
        assert_eq!(reader.open().name, "Ezekiel");
    }

    #[test]
    fn failures_are_shown_and_can_be_retried() {
        let mut reader = reader(&[&["jps1917"], &["kjv"]]);
        let fetches = reader.requests();
        assert_eq!(fetches.len(), 2);
        assert!(reader.requests().is_empty(), "nothing is asked for twice");
        for fetch in &fetches {
            reader.receive(fetch, Err("no connection".to_owned()));
        }
        let page = reader.page();
        assert_eq!(page.failed, [(edition("kjv"), "no connection".to_owned())]);
        assert_eq!(
            page.panels[0].columns[0].editions[0].1,
            Status::Failed("no connection".to_owned())
        );
        reader.retry();
        load(&mut reader);
        let page = reader.page();
        assert_eq!(page.failed, []);
        assert_eq!(page.panels.len(), 2);
    }

    #[test]
    fn placing_editions_adds_and_removes_columns() {
        let mut reader = reader(&[&["miqra"], &["jps1917"]]);
        reader.place(&edition("koren"), Placement::Column(1));
        reader.place(&edition("miqra"), Placement::NewColumn);
        let ids = |reader: &Reader| -> Vec<Vec<String>> {
            reader
                .columns()
                .iter()
                .map(|column| column.iter().map(|edition| edition.id.clone()).collect())
                .collect()
        };
        assert_eq!(ids(&reader), [vec!["jps1917", "koren"], vec!["miqra"]]);
        reader.move_column_left(1);
        reader.place(&edition("jps1917"), Placement::Hidden);
        assert_eq!(ids(&reader), [["miqra"], ["koren"]]);
        reader.place(&edition("miqra"), Placement::Hidden);
        reader.place(&edition("koren"), Placement::Hidden);
        assert_eq!(reader.columns(), [] as [Vec<Arc<Edition>>; 0]);
        assert_eq!(reader.requests(), []);
        assert!(reader.page().panels.is_empty());
    }

    #[test]
    fn chapters_without_numbers_can_be_stepped_through() {
        let chapters = [Label::Prologue, chapter(1), Label::Letter('A'), chapter(4)];
        assert_eq!(nearest(&chapters, Label::Letter('A')), 2);
        assert_eq!(nearest(&chapters, chapter(3)), 3);
        assert_eq!(nearest(&chapters, chapter(900)), 3);
        assert_eq!(nearest(&chapters, Label::Title), 0);
        assert_eq!(nearest(&[Label::Title], chapter(1)), 0);
    }

    #[test]
    fn every_arrangement_lists_every_book() {
        for &arrangement in Arrangement::ALL {
            let list = book_list(arrangement);
            for book in Book::ALL {
                let lists =
                    |item: &ListItem| item.books.contains(book) || item.continued_by.contains(book);
                assert!(list.iter().any(lists), "{arrangement:?} lost {book}");
            }
        }
    }
}
