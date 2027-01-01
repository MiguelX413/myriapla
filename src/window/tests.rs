use super::*;
use slint::Model;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use std::path::Path;
use std::time::{Duration, Instant};

/// A screen that isn't there.
struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(Rc::<MinimalSoftwareWindow>::clone(&self.0))
    }
}

/// Opens the window with these shipped editions in a column each. Slint allows one
/// platform per thread, and each test has a thread.
fn window(ids: &[&str]) -> MainWindow {
    let screen = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(screen))).unwrap();
    let (editions, versifications) =
        myriapla::files::load(&[Path::new(env!("CARGO_MANIFEST_DIR")).join("data")]);
    assert_eq!(editions.problems, []);
    let window = open_with(editions, versifications, ids).unwrap();
    wait(&window);
    window
}

/// Waits until everything that was asked for has arrived.
fn wait(window: &MainWindow) {
    let start = Instant::now();
    loop {
        window.invoke_fetched();
        let waiting = |notices: ModelRc<SharedString>| notices.iter().any(|n| n.ends_with('…'));
        if !waiting(window.get_notices())
            && !window
                .get_panels()
                .iter()
                .any(|panel| waiting(panel.notices))
        {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "still waiting");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn open_book(window: &MainWindow, name: &str) {
    let line = window
        .get_books()
        .iter()
        .position(|line| line.name == name && !line.heading)
        .unwrap();
    window.invoke_book_opened(number(line));
    wait(window);
}

fn titles(window: &MainWindow) -> Vec<String> {
    let panels = window.get_panels();
    panels.iter().map(|panel| panel.title.to_string()).collect()
}

/// The texts of a row, column after column.
fn texts(panel: &PanelView, label: &str) -> Vec<String> {
    let row = panel.rows.iter().find(|row| row.label == label).unwrap();
    row.cells
        .iter()
        .flat_map(|cell| cell.iter().collect::<Vec<_>>())
        .map(|passage| passage.text.to_string())
        .collect()
}

/// The headings of a row's passages, column after column.
fn headings(panel: &PanelView, label: &str) -> Vec<String> {
    let row = panel.rows.iter().find(|row| row.label == label).unwrap();
    row.cells
        .iter()
        .flat_map(|cell| cell.iter().collect::<Vec<_>>())
        .map(|passage| passage.heading.to_string())
        .collect()
}

#[test]
fn hebrew_and_english_line_up_despite_their_numbering() {
    let window = window(&["leningrad", "jps1917", "kjv", "sblgnt"]);
    assert!(window.get_choosing_arrangement());
    open_book(&window, "Psalms");
    window.invoke_chapter_chosen(0, 50);
    wait(&window);
    assert_eq!(titles(&window), ["Psalms 51"]);
    let panel = window.get_panels().row_data(0).unwrap();
    let found = texts(&panel, "3");
    assert!(found[0].starts_with("חָ"), "{found:?}");
    assert!(found[1].starts_with("Be gracious unto me"), "{found:?}");
    assert!(found[2].starts_with("Have mercy upon me"), "{found:?}");
    assert_eq!(headings(&panel, "3"), ["", "", "1"]);
    assert_eq!(headings(&panel, "1–2"), ["", "", "Title"]);
    assert!(texts(&panel, "1–2")[2].starts_with("To the chief"));
    let notices: Vec<_> = window.get_notices().iter().collect();
    assert_eq!(notices, ["Psalms isn't in SBLGNT."]);
}

#[test]
fn a_verse_from_another_chapter_says_so() {
    let window = window(&["kjv", "jps1917"]);
    open_book(&window, "Genesis");
    window.invoke_chapter_chosen(0, 30);
    wait(&window);
    let panel = window.get_panels().row_data(0).unwrap();
    assert_eq!(panel.rows.row_count(), 55);
    assert_eq!(headings(&panel, "54"), ["", ""]);
    assert_eq!(headings(&panel, "55"), ["", "32:1"]);
    assert!(texts(&panel, "55")[1].contains("Laban"));
}

#[test]
fn editions_can_be_interlined_from_the_list() {
    let window = window(&["leningrad"]);
    let line = |window: &MainWindow, name: &str| {
        let position = window.get_editions().iter().position(|e| e.name == name);
        number(position.unwrap())
    };
    let choices: Vec<_> = window.get_placements().iter().collect();
    assert_eq!(choices, ["Not shown", "Column 1", "New column"]);
    window.invoke_edition_placed(line(&window, "JPS 1917"), 1);
    wait(&window);
    let panel = window.get_panels().row_data(0).unwrap();
    assert_eq!(panel.headings.row_count(), 1);
    let cell = panel.rows.row_data(0).unwrap().cells.row_data(0).unwrap();
    let editions: Vec<_> = cell.iter().map(|passage| passage.heading).collect();
    assert_eq!(editions, ["Leningrad", "JPS 1917"]);
    window.invoke_edition_placed(line(&window, "JPS 1917"), 0);
    window.invoke_edition_placed(line(&window, "Leningrad Codex"), 0);
    wait(&window);
    assert_eq!(window.get_panels().row_count(), 0);
    assert_eq!(window.get_notices().row_count(), 1);
}

#[test]
fn arrangements_change_the_list_but_not_the_page() {
    let window = window(&["swete"]);
    window.invoke_arrangement_chosen(3);
    assert_eq!(
        window.get_books().row_data(0).unwrap().name,
        "Old Testament"
    );
    open_book(&window, "Esther");
    assert_eq!(titles(&window), ["Esther A"]);
    window.invoke_arrangement_chosen(1);
    assert_eq!(titles(&window), ["Greek Esther A"]);
}

#[test]
fn a_chapter_that_an_edition_lacks_is_mentioned() {
    let window = window(&["swete", "jps1917"]);
    window.invoke_arrangement_chosen(3);
    open_book(&window, "Esther");
    let notices: Vec<_> = window.get_notices().iter().collect();
    assert_eq!(notices, ["Esther A isn't in JPS 1917."]);
    window.invoke_next();
    wait(&window);
    assert_eq!(titles(&window), ["Esther 1"]);
    assert_eq!(window.get_notices().row_count(), 0);
}

#[test]
fn the_arrangement_decides_whether_psalm_151_is_a_psalm() {
    let window = window(&["jps1917", "swete"]);
    let names = |window: &MainWindow| -> Vec<_> {
        let books = window.get_books();
        books.iter().map(|line| line.name.to_string()).collect()
    };
    for (arrangement, after) in [(0, "Proverbs"), (1, "Proverbs"), (2, "Proverbs")] {
        window.invoke_arrangement_chosen(arrangement);
        let names = names(&window);
        assert_eq!(names.iter().filter(|name| *name == "Psalm 151").count(), 1);
        open_book(&window, "Psalms");
        for panel in window.get_panels().iter() {
            assert_eq!(panel.chapters.row_count(), 150);
        }
        window.invoke_chapter_chosen(0, 149);
        window.invoke_next();
        wait(&window);
        let open = usize::try_from(window.get_open_book()).unwrap();
        assert_eq!(names[open], after);
        open_book(&window, "Psalm 151");
        assert_eq!(titles(&window), ["Psalm 151"]);
    }

    // Still open, it becomes the last psalm.
    window.invoke_arrangement_chosen(3);
    assert_eq!(titles(&window), ["Psalms 151"]);
    let names = names(&window);
    assert!(!names.contains(&"Psalm 151".to_owned()));
    let open = usize::try_from(window.get_open_book()).unwrap();
    assert_eq!(names[open..open + 2], ["Psalms", "Job"]);
    let notices: Vec<_> = window.get_notices().iter().collect();
    assert_eq!(notices, ["Psalms 151 isn't in JPS 1917."]);
    // Reached from either side, though the leading edition lacks it.
    window.invoke_previous();
    wait(&window);
    assert_eq!(titles(&window), ["Psalms 150"]);
    window.invoke_next();
    wait(&window);
    assert_eq!(titles(&window), ["Psalms 151"]);
    let panel = window.get_panels().row_data(0).unwrap();
    assert_eq!((panel.chapter, panel.chapters.row_count()), (150, 151));
    assert!(texts(&panel, "1")[0].starts_with("Οὗτος ὁ ψαλμὸς"));
    window.invoke_next();
    window.invoke_previous();
    wait(&window);
    assert_eq!(titles(&window), ["Psalms 151"]);
    // And apart again elsewhere.
    window.invoke_arrangement_chosen(0);
    assert_eq!(titles(&window), ["Psalm 151"]);
}

#[test]
fn daniel_is_titled_as_each_tradition_has_it() {
    let window = window(&["kjv", "swete"]);
    window.invoke_arrangement_chosen(2);
    open_book(&window, "Daniel");
    assert_eq!(titles(&window), ["Daniel 1", "Daniel 1 – Greek Daniel"]);
    window.invoke_chapter_chosen(0, 13);
    wait(&window);
    assert_eq!(titles(&window), ["Daniel 13", "Daniel 13"]);
    window.invoke_arrangement_chosen(3);
    assert_eq!(titles(&window), ["Susanna", "Susanna"]);
    assert_eq!(window.get_panels().row_data(0).unwrap().chapter, 0);
    window.invoke_arrangement_chosen(1);
    assert_eq!(titles(&window), ["Susanna", "Susanna"]);
    for panel in window.get_panels().iter() {
        assert_ne!(texts(&panel, "1")[0], "");
    }
}

/// Asks the services for a chapter of every online edition.
#[test]
#[ignore = "uses the network"]
fn online_editions_can_be_read() {
    let editions = Editions::load(&[Path::new(env!("CARGO_MANIFEST_DIR")).join("data/editions")]);
    let online: Vec<_> = editions
        .editions
        .iter()
        .filter(|edition| edition.source.service().is_some())
        .map(|edition| edition.id.as_str())
        .collect();
    let window = window(&online);
    for book in ["Genesis", "Nehemiah", "Psalm 151", "John"] {
        open_book(&window, book);
        assert!(!window.get_can_retry(), "{book}");
        for panel in window.get_panels().iter() {
            for text in texts(&panel, "1") {
                assert!(!text.is_empty(), "{book} in {:?}", panel.headings);
            }
        }
    }
}
