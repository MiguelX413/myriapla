//! Connects the reader to the window.

// Generated code isn't held to our lints.
#[allow(clippy::pedantic)]
mod ui {
    slint::include_modules!();
}

use crate::fetch::{Fetcher, Found};
use myriapla::align::VerseNumber;
use myriapla::arrangement::Arrangement;
use myriapla::files::Editions;
use myriapla::library::Edition;
use myriapla::reader::{
    Chapter, ListItem, Page, Panel, Placement, Reader, Shown, Status, book_list, numbers,
};
use myriapla::reference::Label;
use myriapla::versification::Versifications;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use ui::{BookLine, EditionLine, MainWindow, PanelView, Passage, VerseRow};

/// Shown at first, as far as they are installed: each in its own column.
const FIRST_COLUMNS: [&str; 4] = ["miqra", "jps1917", "sblgnt", "kjv"];

struct State {
    reader: Reader,
    editions: Editions,
    /// As in the window's list.
    books: Vec<ListItem>,
    fetcher: Fetcher,
    results: Receiver<Found>,
}

pub fn open(
    editions: Editions,
    versifications: Versifications,
) -> Result<MainWindow, slint::PlatformError> {
    open_with(editions, versifications, &FIRST_COLUMNS)
}

fn open_with(
    editions: Editions,
    versifications: Versifications,
    columns: &[&str],
) -> Result<MainWindow, slint::PlatformError> {
    let window = MainWindow::new()?;
    let (sender, results) = mpsc::channel();
    let weak = window.as_weak();
    let fetcher = Fetcher::new(&sender, move || {
        // Fails only when the program is closing.
        let _ = weak.upgrade_in_event_loop(|window| window.invoke_fetched());
    });
    let columns = columns
        .iter()
        .filter_map(|id| editions.by_id(id))
        .map(|edition| vec![Arc::clone(edition)])
        .collect();
    let arrangement = Arrangement::ALL[0];
    let state = Rc::new(RefCell::new(State {
        reader: Reader::new(arrangement, columns, versifications),
        editions,
        books: book_list(arrangement),
        fetcher,
        results,
    }));

    window.set_arrangements(strings(Arrangement::ALL.iter().map(|found| found.name())));
    window.set_choosing_arrangement(true);
    window.set_books(book_lines(&state.borrow().books));
    window.set_problems(strings(
        state
            .borrow()
            .editions
            .problems
            .iter()
            .map(|(path, error)| format!("{} can't be used: {error}", path.display())),
    ));

    // Runs a change to the state, then shows the result.
    let on = |change: fn(&mut State, i32, i32)| {
        let state = Rc::clone(&state);
        let weak = window.as_weak();
        move |a: i32, b: i32| {
            let Some(window) = weak.upgrade() else { return };
            let mut state = state.borrow_mut();
            change(&mut state, a, b);
            state.show(&window);
        }
    };
    let chosen = on(State::choose_arrangement);
    let shown = (Rc::clone(&state), window.as_weak());
    window.on_arrangement_chosen(move |index| {
        chosen(index, 0);
        if let (state, Some(window)) = (&shown.0, shown.1.upgrade()) {
            window.set_books(book_lines(&state.borrow().books));
        }
    });
    let opened = on(State::open_book);
    window.on_book_opened(move |index| opened(index, 0));
    window.on_chapter_chosen(on(State::go_to));
    let previous = on(|state, _, _| state.reader.previous());
    window.on_previous(move || previous(0, 0));
    let next = on(|state, _, _| state.reader.next());
    window.on_next(move || next(0, 0));
    let retry = on(|state, _, _| state.reader.retry());
    window.on_retry(move || retry(0, 0));
    window.on_edition_placed(on(State::place));
    let moved = on(|state, column, _| state.reader.move_column_left(index(column)));
    window.on_column_moved_left(move |column| moved(column, 0));
    let received = on(|state, _, _| state.receive());
    window.on_fetched(move || received(0, 0));

    state.borrow_mut().show(&window);
    Ok(window)
}

fn book_lines(books: &[ListItem]) -> ModelRc<BookLine> {
    model(books.iter().map(|item| BookLine {
        name: item.name.into(),
        depth: number(item.depth),
        heading: item.books.is_empty(),
    }))
}

/// An index from the interface. Negative ones, for no choice, match nothing.
fn index(index: i32) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

fn number(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(-1)
}

impl State {
    fn choose_arrangement(&mut self, chosen: i32, _: i32) {
        if let Some(&arrangement) = Arrangement::ALL.get(index(chosen)) {
            self.reader.set_arrangement(arrangement);
            self.books = book_list(arrangement);
        }
    }

    fn open_book(&mut self, line: i32, _: i32) {
        if let Some(&item) = self.books.get(index(line)) {
            self.reader.open_entry(item);
        }
    }

    fn go_to(&mut self, panel: i32, chapter: i32) {
        let page = self.reader.page();
        let chosen = page
            .panels
            .get(index(panel))
            .and_then(|panel| panel.chapters.get(index(chapter)));
        if let Some(chapter) = chosen {
            self.reader.go_to(index(panel), chapter);
        }
    }

    /// The choices are as in [`State::placements`].
    fn place(&mut self, edition: i32, choice: i32) {
        let Some(edition) = self.editions.editions.get(index(edition)) else {
            return;
        };
        let columns = self.reader.columns().len();
        let placement = match index(choice) {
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

    fn receive(&mut self) {
        while let Ok((fetch, found)) = self.results.try_recv() {
            self.reader.receive(&fetch, found);
        }
    }

    fn show(&mut self, window: &MainWindow) {
        for fetch in self.reader.requests() {
            self.fetcher.fetch(fetch);
        }
        let arrangement = Arrangement::ALL
            .iter()
            .position(|found| *found == self.reader.arrangement());
        window.set_arrangement(arrangement.map_or(-1, number));
        let open = self.reader.open().books;
        let line = self.books.iter().position(|item| item.books == open);
        window.set_open_book(line.map_or(-1, number));
        let page = self.reader.page();
        let mut notices = notices(&page);
        if self.editions.editions.is_empty() {
            notices.push("No editions were found beside the program.".to_owned());
        }
        window.set_notices(strings(notices));
        window.set_can_retry(
            !page.failed.is_empty()
                || page.panels.iter().any(|panel| {
                    panel
                        .columns
                        .iter()
                        .flat_map(|column| &column.editions)
                        .any(|shown| matches!(shown.status, Status::Failed(_)))
                }),
        );
        window.set_panels(model(
            page.panels.iter().map(|panel| panel_view(page.name, panel)),
        ));
        window.set_placements(strings(self.placements()));
        window.set_columns(strings(
            self.reader
                .columns()
                .iter()
                .map(|column| names(column.iter().map(|edition| &edition.name))),
        ));
        window.set_editions(model(self.editions.editions.iter().map(|edition| {
            EditionLine {
                name: edition.name.as_str().into(),
                details: details(edition).into(),
                placement: match self.reader.placement(edition) {
                    Placement::Column(column) => number(column + 1),
                    Placement::Hidden | Placement::NewColumn => 0,
                },
            }
        })));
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
    let chapter = panel
        .chapters
        .iter()
        .position(|found| *found == panel.chapter);
    PanelView {
        title: title(
            name,
            &panel.chapter,
            panel.version,
            panel.chapters.len() == 1,
        )
        .into(),
        chapter: chapter.map_or(-1, number),
        chapters: strings(panel.chapters.iter().map(|chapter| match &chapter.shown {
            Shown::Label(shown) => label(*shown),
            Shown::Name(name) => name.clone(),
        })),
        headings: strings(
            panel
                .columns
                .iter()
                .map(|column| names(column.editions.iter().map(|shown| &shown.edition.name))),
        ),
        notices: strings(notices),
        rows: model(panel.rows.iter().map(|row| {
            let mut verses = row.verses.iter();
            let row_number = reference(&panel.numbers(row), panel.chapter.label);
            VerseRow {
                label: row_number.as_str().into(),
                cells: model(panel.columns.iter().map(|column| {
                    let alone = column.editions.len() == 1;
                    let passages = column.editions.iter().zip(verses.by_ref());
                    model(passages.map(|(shown, lines)| {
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
                            heading: heading.join(" ").trim_end().into(),
                            text: texts.join("\n").into(),
                            right_to_left: shown.edition.right_to_left(),
                            // Not while it is on its way.
                            missing: lines.is_empty() && shown.status == Status::Ready,
                        }
                    }))
                })),
            }
        })),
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

fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(items.collect::<VecModel<T>>())
}

fn strings<T: Into<SharedString>>(items: impl IntoIterator<Item = T>) -> ModelRc<SharedString> {
    model(items.into_iter().map(Into::into))
}

#[cfg(test)]
mod tests;
