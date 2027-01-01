//! What the window shows, and what the reader can do in it. Knows nothing of the
//! window itself.

use crate::fetch::{Fetcher, Found};
use myriapla::align::{Row, VerseNumber};
use myriapla::arrangement::Arrangement;
use myriapla::files::Editions;
use myriapla::library::Edition;
use myriapla::reader::{
    Chapter, ListItem, Page, Panel, Placement, Reader, Shown, Status, book_list, numbers,
};
use myriapla::reference::Label;
use myriapla::versification::Versifications;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

/// Shown at first, as far as they are installed: each in its own column.
const FIRST_COLUMNS: [&str; 4] = ["miqra", "jps1917", "sblgnt", "kjv"];

/// Something the reader did. Numbers are positions in the lists of the [`View`].
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Action {
    /// Only asks for the view.
    Show,
    Arrange {
        arrangement: usize,
    },
    OpenBook {
        line: usize,
    },
    GoTo {
        panel: usize,
        chapter: usize,
    },
    Previous,
    Next,
    Retry,
    Place {
        edition: usize,
        placement: usize,
    },
    MoveColumnLeft {
        column: usize,
    },
}

/// Everything the window shows.
#[derive(Clone, Debug, Serialize)]
pub struct View {
    /// Rises with each change, so that the page can tell which of two views is newer.
    pub revision: u64,
    pub arrangements: Vec<&'static str>,
    /// `None` until the reader has chosen one.
    pub arrangement: Option<usize>,
    pub books: Vec<BookLine>,
    pub open_book: Option<usize>,
    pub panels: Vec<PanelView>,
    pub notices: Vec<String>,
    pub can_retry: bool,
    pub editions: Vec<EditionLine>,
    /// Where an edition can be placed.
    pub placements: Vec<String>,
    /// The editions in each column.
    pub columns: Vec<String>,
    /// Files that can't be used, and why.
    pub problems: Vec<String>,
}

/// A line in the list of books.
#[derive(Clone, Debug, Serialize)]
pub struct BookLine {
    pub name: &'static str,
    pub depth: usize,
    /// Whether it is a division's name, which can't be opened.
    pub heading: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct PanelView {
    pub title: String,
    pub chapter: Option<usize>,
    pub chapters: Vec<String>,
    /// The editions in each column.
    pub headings: Vec<String>,
    pub notices: Vec<String>,
    pub rows: Vec<VerseRow>,
}

#[derive(Clone, Debug, Serialize)]
pub struct VerseRow {
    pub label: String,
    /// The passages of each column.
    pub cells: Vec<Vec<Passage>>,
}

/// One edition's text of a verse.
#[derive(Clone, Debug, Serialize)]
pub struct Passage {
    /// The edition, if several share the column, and the verse's number in it, if that
    /// isn't the row's.
    pub heading: String,
    pub text: String,
    pub language: String,
    pub right_to_left: bool,
    pub missing: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct EditionLine {
    pub name: String,
    pub details: String,
    pub placement: usize,
}

/// The state of the program while it runs.
pub struct Session {
    reader: Reader,
    editions: Editions,
    /// As in the window's list.
    books: Vec<ListItem>,
    arrangement_chosen: bool,
    revision: u64,
    fetcher: Fetcher,
    results: Receiver<Found>,
}

impl Session {
    /// `notify` is called from another thread when there is something to
    /// [receive](Self::receive), but not before the first [action](Self::act).
    pub fn new(
        editions: Editions,
        versifications: Versifications,
        notify: impl Fn() + Clone + Send + 'static,
    ) -> Self {
        Self::with_columns(editions, versifications, &FIRST_COLUMNS, notify)
    }

    fn with_columns(
        editions: Editions,
        versifications: Versifications,
        columns: &[&str],
        notify: impl Fn() + Clone + Send + 'static,
    ) -> Self {
        let (sender, results) = mpsc::channel();
        let columns = columns
            .iter()
            .filter_map(|id| editions.by_id(id))
            .map(|edition| vec![Arc::clone(edition)])
            .collect();
        let arrangement = Arrangement::ALL[0];
        Self {
            reader: Reader::new(arrangement, columns, versifications),
            editions,
            books: book_list(arrangement),
            arrangement_chosen: false,
            revision: 0,
            fetcher: Fetcher::new(&sender, notify),
            results,
        }
    }

    /// Positions that don't exist are ignored.
    pub fn act(&mut self, action: &Action) {
        match *action {
            Action::Show => {}
            Action::Arrange { arrangement } => self.arrange(arrangement),
            Action::OpenBook { line } => {
                if let Some(&item) = self.books.get(line) {
                    self.reader.open_entry(item);
                }
            }
            Action::GoTo { panel, chapter } => self.go_to(panel, chapter),
            Action::Previous => self.reader.previous(),
            Action::Next => self.reader.next(),
            Action::Retry => self.reader.retry(),
            Action::Place { edition, placement } => self.place(edition, placement),
            Action::MoveColumnLeft { column } => self.reader.move_column_left(column),
        }
        self.changed();
    }

    /// Takes what has been fetched. Returns whether there was anything.
    pub fn receive(&mut self) -> bool {
        let mut any = false;
        while let Ok((fetch, found)) = self.results.try_recv() {
            self.reader.receive(&fetch, found);
            any = true;
        }
        if any {
            self.changed();
        }
        any
    }

    fn changed(&mut self) {
        self.revision += 1;
        for fetch in self.reader.requests() {
            self.fetcher.fetch(fetch);
        }
    }

    fn arrange(&mut self, chosen: usize) {
        if let Some(&arrangement) = Arrangement::ALL.get(chosen) {
            self.reader.set_arrangement(arrangement);
            self.books = book_list(arrangement);
            self.arrangement_chosen = true;
        }
    }

    fn go_to(&mut self, panel: usize, chapter: usize) {
        let page = self.reader.page();
        let chosen = page
            .panels
            .get(panel)
            .and_then(|panel| panel.chapters.get(chapter));
        if let Some(chapter) = chosen {
            self.reader.go_to(panel, chapter);
        }
    }

    /// The choices are as in [`Session::placements`].
    fn place(&mut self, edition: usize, choice: usize) {
        let Some(edition) = self.editions.editions.get(edition) else {
            return;
        };
        let columns = self.reader.columns().len();
        let placement = match choice {
            0 => Placement::Hidden,
            column if column <= columns => Placement::Column(column - 1),
            column if column == columns + 1 => Placement::NewColumn,
            _ => return,
        };
        self.reader.place(edition, placement);
    }

    fn placements(&self) -> Vec<String> {
        let mut choices = vec!["Not shown".to_owned()];
        choices.extend((1..=self.reader.columns().len()).map(|column| format!("Column {column}")));
        choices.push("New column".to_owned());
        choices
    }

    #[must_use]
    pub fn view(&self) -> View {
        let arrangement = Arrangement::ALL
            .iter()
            .position(|found| *found == self.reader.arrangement());
        let open = self.reader.open().books;
        let page = self.reader.page();
        let mut notices = notices(&page);
        if self.editions.editions.is_empty() {
            notices.push("No editions were found beside the program.".to_owned());
        }
        let mut shown = page
            .panels
            .iter()
            .flat_map(|panel| &panel.columns)
            .flat_map(|column| &column.editions);
        View {
            revision: self.revision,
            arrangements: Arrangement::ALL.iter().map(|found| found.name()).collect(),
            arrangement: arrangement.filter(|_| self.arrangement_chosen),
            books: self
                .books
                .iter()
                .map(|item| BookLine {
                    name: item.name,
                    depth: item.depth,
                    heading: item.books.is_empty(),
                })
                .collect(),
            open_book: self.books.iter().position(|item| item.books == open),
            notices,
            can_retry: !page.failed.is_empty()
                || shown.any(|shown| matches!(shown.status, Status::Failed(_))),
            panels: page
                .panels
                .iter()
                .map(|panel| panel_view(page.name, panel))
                .collect(),
            editions: self
                .editions
                .editions
                .iter()
                .map(|edition| EditionLine {
                    name: edition.name.clone(),
                    details: details(edition),
                    placement: match self.reader.placement(edition) {
                        Placement::Column(column) => column + 1,
                        Placement::Hidden | Placement::NewColumn => 0,
                    },
                })
                .collect(),
            placements: self.placements(),
            columns: self
                .reader
                .columns()
                .iter()
                .map(|column| names(column.iter().map(|edition| &edition.name)))
                .collect(),
            problems: self
                .editions
                .problems
                .iter()
                .map(|(path, error)| format!("{} can't be used: {error}", path.display()))
                .collect(),
        }
    }
}

fn details(edition: &Edition) -> String {
    let source = match edition.source.service() {
        Some(service) => format!("from {service}"),
        None => "on this computer".to_owned(),
    };
    format!("{}, {source}", edition.licence)
}

/// What to say about the page as a whole.
fn notices(page: &Page) -> Vec<String> {
    let mut notices = Vec::new();
    for (edition, error) in &page.failed {
        notices.push(format!(
            "The contents of {} couldn't be read: {error}",
            edition.name
        ));
    }
    if !page.waiting.is_empty() {
        let editions = names(page.waiting.iter().map(|edition| &edition.short_name));
        notices.push(format!("Looking up the contents of {editions}…"));
    }
    if !page.without.is_empty() {
        let editions = names(page.without.iter().map(|edition| &edition.short_name));
        notices.push(format!("{} isn't in {editions}.", passage_name(page)));
    }
    if let (Some(panel), false) = (page.panels.first(), page.without_chapter.is_empty()) {
        let editions = names(
            page.without_chapter
                .iter()
                .map(|edition| &edition.short_name),
        );
        let chapter = title(page.name, &panel.chapter, None, false);
        notices.push(format!("{chapter} isn't in {editions}."));
    }
    if page.panels.is_empty() && page.waiting.is_empty() && page.failed.is_empty() {
        notices.push("None of the chosen editions has this. Choose others under Editions.".into());
    }
    if page.panels.len() > 1 {
        notices.push(
            "Editions whose verses can't be matched in this book yet are shown apart.".into(),
        );
    }
    notices
}

/// What to call the open passage when saying that an edition lacks it.
fn passage_name(page: &Page) -> String {
    match &page.joined_chapter {
        Some(chapter) => title(page.name, chapter, None, false),
        None => page.name.to_owned(),
    }
}

/// `alone` is for books of one chapter, which go by their name.
fn title(book: &str, chapter: &Chapter, version: Option<&str>, alone: bool) -> String {
    let mut title = match &chapter.shown {
        Shown::Name(name) => name.clone(),
        Shown::Label(_) if alone => book.to_owned(),
        Shown::Label(shown) => format!("{book} {}", label(*shown)),
    };
    if let Some(version) = version.filter(|version| *version != book) {
        title.push_str(" – ");
        title.push_str(version);
    }
    title
}

fn panel_view(name: &str, panel: &Panel) -> PanelView {
    let statuses = || panel.columns.iter().flat_map(|column| &column.editions);
    let notices = statuses().filter_map(|shown| match &shown.status {
        Status::Waiting => Some(format!("Fetching {}…", shown.edition.short_name)),
        Status::Failed(error) => Some(format!("{}: {error}", shown.edition.short_name)),
        Status::Ready => None,
    });
    PanelView {
        title: title(
            name,
            &panel.chapter,
            panel.version,
            panel.chapters.len() == 1,
        ),
        chapter: panel
            .chapters
            .iter()
            .position(|found| *found == panel.chapter),
        chapters: panel
            .chapters
            .iter()
            .map(|chapter| match &chapter.shown {
                Shown::Label(shown) => label(*shown),
                Shown::Name(name) => name.clone(),
            })
            .collect(),
        headings: panel
            .columns
            .iter()
            .map(|column| names(column.editions.iter().map(|shown| &shown.edition.name)))
            .collect(),
        notices: notices.collect(),
        rows: panel.rows.iter().map(|row| verse_row(panel, row)).collect(),
    }
}

fn verse_row(panel: &Panel, row: &Row) -> VerseRow {
    let mut verses = row.verses.iter();
    let row_number = reference(&panel.numbers(row), panel.chapter.label);
    let cells = panel.columns.iter().map(|column| {
        let alone = column.editions.len() == 1;
        let passages = column.editions.iter().zip(verses.by_ref());
        passages
            .map(|(shown, lines)| {
                let number = reference(&numbers(lines), panel.chapter.label);
                let mut heading = Vec::new();
                if !alone {
                    heading.push(shown.edition.short_name.as_str());
                }
                if number != row_number {
                    heading.push(&number);
                }
                let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
                Passage {
                    heading: heading.join(" ").trim_end().to_owned(),
                    text: texts.join("\n"),
                    language: shown.edition.language.clone(),
                    right_to_left: shown.edition.right_to_left(),
                    // Not while it is on its way.
                    missing: lines.is_empty() && shown.status == Status::Ready,
                }
            })
            .collect()
    });
    VerseRow {
        cells: cells.collect(),
        label: row_number,
    }
}

/// `3`, `1–2`, or `31:55` if it isn't in the chapter that is open.
fn reference(numbers: &[VerseNumber], chapter: Label) -> String {
    let show = |number: &VerseNumber| {
        if number.chapter == chapter {
            label(number.label)
        } else {
            format!("{}:{}", label(number.chapter), label(number.label))
        }
    };
    match numbers {
        [] => String::new(),
        [only] => show(only),
        [first, .., last] => {
            let plain = |number: &VerseNumber| matches!(number.label, Label::Number(..));
            if plain(first) && first.chapter == last.chapter {
                format!("{}–{}", show(first), label(last.label))
            } else {
                numbers.iter().map(show).collect::<Vec<_>>().join(", ")
            }
        }
    }
}

fn label(label: Label) -> String {
    match label {
        Label::Title => "Title".to_owned(),
        Label::Prologue => "Prologue".to_owned(),
        label => label.to_string(),
    }
}

fn names<'a>(names: impl Iterator<Item = &'a String>) -> String {
    names.map(String::as_str).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests;
