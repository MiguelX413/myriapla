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
    let editions = Editions::load(&[Path::new(env!("CARGO_MANIFEST_DIR")).join("data/editions")]);
    assert_eq!(editions.problems, []);
    let window = open_with(editions, ids).unwrap();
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

#[test]
fn hebrew_and_english_line_up_and_others_stand_apart() {
    let window = window(&["leningrad", "jps1917", "kjv", "sblgnt"]);
    assert!(window.get_choosing_arrangement());
    open_book(&window, "Psalms");
    window.invoke_chapter_chosen(0, 50);
    wait(&window);
    assert_eq!(titles(&window), ["Psalms 51", "Psalms 51"]);
    let panels: Vec<_> = window.get_panels().iter().collect();
    let found = texts(&panels[0], "3");
    assert!(found[0].starts_with("חָ"), "{found:?}");
    assert!(found[1].starts_with("Be gracious unto me"), "{found:?}");
    assert!(texts(&panels[1], "1")[0].starts_with("Have mercy upon me"));
    assert!(texts(&panels[1], "Title")[0].starts_with("To the chief"));
    let notices: Vec<_> = window.get_notices().iter().collect();
    assert_eq!(notices[0], "Psalms isn't in SBLGNT.");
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
    let editions: Vec<_> = cell.iter().map(|passage| passage.edition).collect();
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
    assert_eq!(titles(&window), ["Greek Esther A"]);
    window.invoke_arrangement_chosen(1);
    assert_eq!(titles(&window), ["Greek Esther A"]);
}

#[test]
fn psalm_151_is_the_last_of_the_psalms() {
    let window = window(&["swete"]);
    window.invoke_arrangement_chosen(3);
    let books: Vec<_> = window.get_books().iter().collect();
    let psalms = books.iter().position(|line| line.name == "Psalms").unwrap();
    assert_eq!(books[psalms + 1].name, "Job");
    assert!(!books.iter().any(|line| line.name == "Psalm 151"));
    open_book(&window, "Job");
    window.invoke_previous();
    wait(&window);
    assert_eq!(titles(&window), ["Psalms 151"]);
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
    for book in ["Genesis", "John"] {
        open_book(&window, book);
        assert!(!window.get_can_retry(), "{book}");
        for panel in window.get_panels().iter() {
            for text in texts(&panel, "1") {
                assert!(!text.is_empty(), "{book} in {:?}", panel.headings);
            }
        }
    }
}
