//! What is open and how it is laid out, independent of the interface and of how
//! texts are fetched.
//!
//! After any change, take [`Reader::requests`], fetch them, hand each response to
//! [`Reader::receive`], and show [`Reader::page`].

use crate::align::{Row, align};
use crate::arrangement::{self, Arrangement};
use crate::book::Book;
use crate::library::{Contents, Edition, Numbering, Request, Verse};
use std::collections::HashMap;
use std::ops::RangeInclusive;

/// A line in the list of books.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub name: &'static str,
    /// How many divisions it is inside.
    pub depth: usize,
    /// What the line opens. Empty for the name of a division.
    pub books: &'static [Book],
}

/// Everything in an arrangement, in order, followed by the remaining books.
#[must_use]
pub fn book_list(arrangement: Arrangement) -> Vec<ListItem> {
    fn add(divisions: &'static [arrangement::Division], depth: usize, list: &mut Vec<ListItem>) {
        for division in divisions {
            list.push(ListItem {
                name: division.name,
                depth,
                books: &[],
            });
            match division.contents {
                arrangement::Contents::Divisions(inner) => add(inner, depth + 1, list),
                arrangement::Contents::Entries(entries) => {
                    for entry in entries {
                        list.push(ListItem {
                            name: entry.name,
                            depth: depth + 1,
                            books: entry.books,
                        });
                        if entry.books.len() > 1 {
                            list.extend(entry.books.chunks(1).map(|book| ListItem {
                                name: book[0].name(),
                                depth: depth + 2,
                                books: book,
                            }));
                        }
                    }
                }
            }
        }
    }
    let mut list = Vec::new();
    add(arrangement.divisions(), 0, &mut list);
    let others = arrangement.other_books();
    if !others.is_empty() {
        list.push(ListItem {
            name: "Other books",
            depth: 0,
            books: &[],
        });
        list.extend(
            Book::ALL
                .chunks(1)
                .filter(|book| others.contains(&book[0]))
                .map(|book| ListItem {
                    name: book[0].name(),
                    depth: 1,
                    books: book,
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
    pub url: String,
    target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Contents(&'static Edition),
    Chapter(&'static Edition, Book, u16),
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
    columns: Vec<Vec<&'static Edition>>,
    /// The open entry: an edition shows the first of these books that it has.
    open: ListItem,
    chapter: u16,
    /// How far ahead of the leading edition's chapter another numbering is, as
    /// set by the reader: Psalm 50 in Greek goes with 51 in English.
    offsets: HashMap<(Numbering, Book), i32>,
    contents: HashMap<&'static str, Loaded<Contents>>,
    chapters: HashMap<(&'static str, Book, u16), Loaded<Vec<Verse>>>,
}

/// What to show.
#[derive(Debug)]
pub struct Page {
    pub name: &'static str,
    /// Side by side, each with its own scrolling. Verses line up only inside a
    /// panel.
    pub panels: Vec<Panel>,
    /// Editions that are chosen but don't have any of the open books.
    pub without: Vec<&'static Edition>,
    /// Editions whose list of books is still being fetched.
    pub waiting: Vec<&'static Edition>,
    /// Editions whose list of books couldn't be fetched, and why.
    pub failed: Vec<(&'static Edition, String)>,
}

#[derive(Debug)]
pub struct Panel {
    pub book: Book,
    pub chapter: u16,
    pub chapters: RangeInclusive<u16>,
    pub columns: Vec<Column>,
    /// Each has a text for every edition, column after column.
    pub rows: Vec<Row>,
}

#[derive(Debug)]
pub struct Column {
    pub editions: Vec<(&'static Edition, Status)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Ready,
    Failed(String),
}

/// The part of a page that an edition belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
    numbering: Numbering,
    book: Book,
    chapter: u16,
}

impl Reader {
    #[must_use]
    pub fn new(arrangement: Arrangement, columns: Vec<Vec<&'static Edition>>) -> Self {
        let open = first_entry(arrangement);
        Self {
            arrangement,
            columns,
            open,
            chapter: 1,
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
        self.arrangement = arrangement;
    }

    #[must_use]
    pub fn columns(&self) -> &[Vec<&'static Edition>] {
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
            self.chapter = 1;
            self.offsets.clear();
        }
    }

    pub fn placement(&self, edition: &Edition) -> Placement {
        self.columns
            .iter()
            .position(|column| column.iter().any(|found| found.id == edition.id))
            .map_or(Placement::Hidden, Placement::Column)
    }

    /// Moves an edition. A column left empty disappears.
    pub fn place(&mut self, edition: &'static Edition, placement: Placement) {
        if self.placement(edition) == placement {
            return;
        }
        for column in &mut self.columns {
            column.retain(|found| found.id != edition.id);
        }
        match placement {
            Placement::Hidden => {}
            Placement::Column(index) if index < self.columns.len() => {
                self.columns[index].push(edition);
            }
            Placement::Column(_) | Placement::NewColumn => self.columns.push(vec![edition]),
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
    pub fn go_to(&mut self, panel: usize, chapter: u16) {
        let places = self.places();
        let Some(first) = places.first().map(|(place, ..)| *place) else {
            return;
        };
        if panel == 0 {
            self.chapter = chapter;
            return;
        }
        let panels = panels(&places);
        let Some(place) = panels.get(panel) else {
            return;
        };
        for (found, edition, _) in &places {
            if found == place {
                self.offsets.insert(
                    (edition.main_numbering(), found.book),
                    i32::from(chapter) - i32::from(first.chapter),
                );
            }
        }
    }

    /// Goes one chapter on, or to the next entry after the last chapter.
    pub fn next(&mut self) {
        match self.first_panel_chapters() {
            Some((chapter, chapters)) if chapter < *chapters.end() => self.chapter = chapter + 1,
            _ => {
                if let Some(item) = self.neighbour(1) {
                    self.open_entry(item);
                }
            }
        }
    }

    /// Goes one chapter back, or to the end of the previous entry.
    pub fn previous(&mut self) {
        match self.first_panel_chapters() {
            Some((chapter, chapters)) if chapter > *chapters.start() => self.chapter = chapter - 1,
            _ => {
                if let Some(item) = self.neighbour(-1) {
                    self.open_entry(item);
                    // Reduced to the last chapter once that is known.
                    self.chapter = u16::MAX;
                }
            }
        }
    }

    fn first_panel_chapters(&self) -> Option<(u16, RangeInclusive<u16>)> {
        let (place, edition, _) = *self.places().first()?;
        Some((
            place.chapter,
            self.known_contents(edition)?.chapters(place.book)?,
        ))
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
        match self.contents.get(edition.id)? {
            Loaded::Ready(contents) => Some(contents),
            _ => None,
        }
    }

    /// The editions that have the open books, each with its column's index.
    fn places(&self) -> Vec<(Place, &'static Edition, usize)> {
        let mut places: Vec<(Place, &'static Edition, usize)> = Vec::new();
        for (column, editions) in self.columns.iter().enumerate() {
            for &edition in editions {
                let Some(contents) = self.known_contents(edition) else {
                    continue;
                };
                let Some((book, chapters)) = self
                    .open
                    .books
                    .iter()
                    .find_map(|&book| Some((book, contents.chapters(book)?)))
                else {
                    continue;
                };
                let (from, offset) = match places.first() {
                    None => (self.chapter, 0),
                    Some((first, lead, _)) => {
                        let key = (edition.main_numbering(), book);
                        let offset = if key == (lead.main_numbering(), first.book) {
                            0
                        } else {
                            self.offsets.get(&key).copied().unwrap_or(0)
                        };
                        (first.chapter, offset)
                    }
                };
                let chapter = (i32::from(from) + offset)
                    .clamp(i32::from(*chapters.start()), i32::from(*chapters.end()));
                let chapter = u16::try_from(chapter).expect("chapters are u16");
                let place = Place {
                    numbering: edition.numbering(book, chapter),
                    book,
                    chapter,
                };
                places.push((place, edition, column));
            }
        }
        places
    }

    /// What has to be fetched to show the page. Each thing is returned once, so
    /// call this only to fetch the result.
    pub fn requests(&mut self) -> Vec<Fetch> {
        let mut fetches = Vec::new();
        for &edition in self.columns.iter().flatten() {
            if self.contents.contains_key(edition.id) {
                continue;
            }
            let state = match edition.contents() {
                Request::Ready(contents) => Loaded::Ready(contents),
                Request::Fetch(url) => {
                    fetches.push(Fetch {
                        url,
                        target: Target::Contents(edition),
                    });
                    Loaded::Waiting
                }
            };
            self.contents.insert(edition.id, state);
        }
        // Until the leading edition's books are known, the chapter isn't either.
        let lead_waits = self
            .columns
            .iter()
            .flatten()
            .map(|edition| &self.contents[edition.id])
            .find(|contents| !matches!(contents, Loaded::Failed(_)))
            .is_some_and(|contents| matches!(contents, Loaded::Waiting));
        if lead_waits {
            return fetches;
        }
        for (place, edition, _) in self.places() {
            let key = (edition.id, place.book, place.chapter);
            if self.chapters.contains_key(&key) {
                continue;
            }
            let state = match edition.chapter(place.book, place.chapter) {
                Ok(Request::Ready(verses)) => Loaded::Ready(verses),
                Ok(Request::Fetch(url)) => {
                    fetches.push(Fetch {
                        url,
                        target: Target::Chapter(edition, place.book, place.chapter),
                    });
                    Loaded::Waiting
                }
                Err(error) => Loaded::Failed(error.to_string()),
            };
            self.chapters.insert(key, state);
        }
        fetches
    }

    /// Takes the response to a request, or the reason there is none. There may be
    /// more [requests](Self::requests) afterwards.
    pub fn receive(&mut self, fetch: &Fetch, response: Result<String, String>) {
        fn load<T, E: ToString>(
            response: Result<String, String>,
            parse: impl FnOnce(&str) -> Result<T, E>,
        ) -> Loaded<T> {
            match response.and_then(|json| parse(&json).map_err(|error| error.to_string())) {
                Ok(value) => Loaded::Ready(value),
                Err(error) => Loaded::Failed(error),
            }
        }
        match fetch.target {
            Target::Contents(edition) => {
                let contents = load(response, Contents::parse);
                self.contents.insert(edition.id, contents);
            }
            Target::Chapter(edition, book, chapter) => {
                let verses = load(response, |json| edition.parse_chapter(book, json));
                self.chapters.insert((edition.id, book, chapter), verses);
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
            panels: Vec::new(),
            without: Vec::new(),
            waiting: Vec::new(),
            failed: Vec::new(),
        };
        for &edition in self.columns.iter().flatten() {
            match self.contents.get(edition.id) {
                Some(Loaded::Ready(_)) => {
                    if !places.iter().any(|(_, found, _)| found.id == edition.id) {
                        page.without.push(edition);
                    }
                }
                Some(Loaded::Failed(error)) => page.failed.push((edition, error.clone())),
                Some(Loaded::Waiting) | None => page.waiting.push(edition),
            }
        }
        for place in panels(&places) {
            let mut columns: Vec<(usize, Column)> = Vec::new();
            let mut texts: Vec<&[Verse]> = Vec::new();
            let mut chapters: Option<RangeInclusive<u16>> = None;
            for (found, edition, column) in &places {
                if *found != place {
                    continue;
                }
                if chapters.is_none() {
                    chapters = self
                        .known_contents(edition)
                        .and_then(|contents| contents.chapters(place.book));
                }
                let status = match self.chapters.get(&(edition.id, place.book, place.chapter)) {
                    Some(Loaded::Ready(verses)) => {
                        texts.push(verses);
                        Status::Ready
                    }
                    Some(Loaded::Failed(error)) => {
                        texts.push(&[]);
                        Status::Failed(error.clone())
                    }
                    Some(Loaded::Waiting) | None => {
                        texts.push(&[]);
                        Status::Waiting
                    }
                };
                match columns.last_mut() {
                    Some((last, shown)) if last == column => {
                        shown.editions.push((edition, status));
                    }
                    _ => columns.push((
                        *column,
                        Column {
                            editions: vec![(edition, status)],
                        },
                    )),
                }
            }
            page.panels.push(Panel {
                book: place.book,
                chapter: place.chapter,
                chapters: chapters.unwrap_or(place.chapter..=place.chapter),
                columns: columns.into_iter().map(|(_, column)| column).collect(),
                rows: align(&texts),
            });
        }
        page
    }
}

/// The distinct places, in order of first appearance.
fn panels(places: &[(Place, &'static Edition, usize)]) -> Vec<Place> {
    let mut panels = Vec::new();
    for (place, ..) in places {
        if !panels.contains(place) {
            panels.push(*place);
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
    use crate::reference::Label;

    fn edition(id: &str) -> &'static Edition {
        Edition::by_id(id).unwrap()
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
                let response = match fetch.target {
                    Target::Contents(edition) if edition.id.starts_with("brenton") => {
                        r#"{"books": [
                            {"id": "GEN", "firstChapterNumber": 1, "lastChapterNumber": 50},
                            {"id": "PSA", "firstChapterNumber": 1, "lastChapterNumber": 151},
                            {"id": "ESG", "firstChapterNumber": 1, "lastChapterNumber": 10}]}"#
                    }
                    Target::Contents(_) => {
                        r#"{"books": [
                            {"id": "GEN", "firstChapterNumber": 1, "lastChapterNumber": 50},
                            {"id": "PSA", "firstChapterNumber": 1, "lastChapterNumber": 150},
                            {"id": "ESG", "firstChapterNumber": 10, "lastChapterNumber": 16},
                            {"id": "JHN", "firstChapterNumber": 1, "lastChapterNumber": 21}]}"#
                    }
                    Target::Chapter(edition, ..) => &chapter_response(edition),
                };
                reader.receive(&fetch, Ok(response.to_owned()));
            }
        }
    }

    fn chapter_response(edition: &Edition) -> String {
        if edition.id == "jps1917" {
            r#"{"versions": [{
                "versionTitle": "The Holy Scriptures: A New Translation (JPS 1917)",
                "text": ["one", "two"]}]}"#
        } else if edition.id == "miqra" {
            r#"{"versions": [{"versionTitle": "Miqra according to the Masorah",
                "text": ["one", "two"]}]}"#
        } else {
            r#"{"chapter": {"content": [
                {"type": "verse", "number": 1, "content": ["one"]},
                {"type": "verse", "number": 2, "content": ["two"]}]}}"#
        }
        .to_owned()
    }

    fn shape(page: &Page) -> Vec<(u16, Vec<Vec<&'static str>>)> {
        page.panels
            .iter()
            .map(|panel| {
                let columns = panel
                    .columns
                    .iter()
                    .map(|column| column.editions.iter().map(|(found, _)| found.id).collect())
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
                (1, vec![vec!["miqra", "jps1917"]]),
                (1, vec![vec!["kjv"], vec!["bsb"]])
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
            [(2, vec![vec!["kjv"], vec!["byzantine"]])]
        );
    }

    #[test]
    fn another_numbering_keeps_its_distance() {
        let mut reader = reader(&[&["kjv"], &["brenton-greek"], &["brenton-english"]]);
        open(&mut reader, "Psalms");
        load(&mut reader);
        reader.go_to(0, 51);
        reader.go_to(1, 50);
        load(&mut reader);
        let brenton = vec![vec!["brenton-greek"], vec!["brenton-english"]];
        assert_eq!(
            shape(&reader.page()),
            [(51, vec![vec!["kjv"]]), (50, brenton.clone())]
        );
        reader.next();
        load(&mut reader);
        assert_eq!(
            shape(&reader.page()),
            [(52, vec![vec!["kjv"]]), (51, brenton)]
        );
        open(&mut reader, "Genesis");
        load(&mut reader);
        assert_eq!(reader.page().panels[1].chapter, 1);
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
                (Book::Esther, 1),
                (Book::GreekEsther, 1),
                (Book::GreekEsther, 10)
            ]
        );
    }

    #[test]
    fn stepping_past_either_end_changes_book() {
        let mut reader = reader(&[&["jps1917"]]);
        load(&mut reader);
        reader.previous();
        assert_eq!(reader.open().name, "Genesis");
        reader.go_to(0, 50);
        reader.next();
        load(&mut reader);
        assert_eq!(reader.open().name, "Exodus");
        assert_eq!(reader.page().panels[0].chapter, 1);
        reader.previous();
        load(&mut reader);
        assert_eq!(reader.open().name, "Genesis");
        assert_eq!(reader.page().panels[0].chapter, 50);
    }

    #[test]
    fn stepping_passes_over_the_parts_of_an_entry() {
        let mut reader = reader(&[&["jps1917"]]);
        open(&mut reader, "Ezekiel");
        reader.go_to(0, 48);
        load(&mut reader);
        reader.go_to(0, 48);
        reader.next();
        assert_eq!(reader.open().books.len(), 5, "the whole of Daniel");
        load(&mut reader);
        reader.go_to(0, 12);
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
        reader.place(edition("koren"), Placement::Column(1));
        reader.place(edition("miqra"), Placement::NewColumn);
        let ids = |reader: &Reader| -> Vec<Vec<&str>> {
            let ids = |column: &Vec<&'static Edition>| column.iter().map(|e| e.id).collect();
            reader.columns().iter().map(ids).collect()
        };
        assert_eq!(ids(&reader), [vec!["jps1917", "koren"], vec!["miqra"]]);
        reader.move_column_left(1);
        reader.place(edition("jps1917"), Placement::Hidden);
        assert_eq!(ids(&reader), [["miqra"], ["koren"]]);
        reader.place(edition("miqra"), Placement::Hidden);
        reader.place(edition("koren"), Placement::Hidden);
        assert_eq!(reader.columns(), [] as [Vec<&Edition>; 0]);
        assert_eq!(reader.requests(), []);
        assert!(reader.page().panels.is_empty());
    }

    #[test]
    fn every_arrangement_lists_every_book() {
        for &arrangement in Arrangement::ALL {
            let list = book_list(arrangement);
            for book in Book::ALL {
                assert!(list.iter().any(|item| item.books.contains(book)));
            }
        }
    }
}
