use super::*;
use std::path::Path;
use std::time::{Duration, Instant};

/// A session with these shipped editions in a column each.
fn session(ids: &[&str]) -> Session {
    let (editions, versifications) =
        myriapla::files::load(&[Path::new(env!("CARGO_MANIFEST_DIR")).join("data")]);
    assert_eq!(editions.problems, []);
    let mut session = Session::with_columns(editions, versifications, ids, || {});
    act(&mut session, Action::Show);
    session
}

/// Waits until everything that was asked for has arrived.
fn act(session: &mut Session, action: Action) -> View {
    session.act(&action);
    let start = Instant::now();
    loop {
        session.receive();
        let view = session.view();
        let mut notices = (view.notices.iter()).chain(view.panels.iter().flat_map(|p| &p.notices));
        if !notices.any(|notice| notice.ends_with('…')) {
            return view;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "still waiting");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn arrange(session: &mut Session, arrangement: usize) -> View {
    act(session, Action::Arrange { arrangement })
}

fn go_to(session: &mut Session, panel: usize, chapter: usize) -> View {
    act(session, Action::GoTo { panel, chapter })
}

fn open_book(session: &mut Session, name: &str) -> View {
    let view = session.view();
    let mut books = view.books.iter();
    let line = books.position(|line| line.name == name && !line.heading);
    let line = line.unwrap();
    act(session, Action::OpenBook { line })
}

fn titles(view: &View) -> Vec<&str> {
    view.panels.iter().map(|panel| &*panel.title).collect()
}

fn passages<'a>(panel: &'a PanelView, label: &str) -> impl Iterator<Item = &'a Passage> {
    let row = panel.rows.iter().find(|row| row.label == label).unwrap();
    row.cells.iter().flatten()
}

/// The texts of a row, column after column.
fn texts<'a>(panel: &'a PanelView, label: &str) -> Vec<&'a str> {
    passages(panel, label).map(|found| &*found.text).collect()
}

/// The headings of a row's passages, column after column.
fn headings<'a>(panel: &'a PanelView, label: &str) -> Vec<&'a str> {
    passages(panel, label)
        .map(|found| &*found.heading)
        .collect()
}

#[test]
fn hebrew_and_english_line_up_despite_their_numbering() {
    let mut session = session(&["leningrad", "jps1917", "kjv", "sblgnt"]);
    open_book(&mut session, "Psalms");
    let view = go_to(&mut session, 0, 50);
    assert_eq!(titles(&view), ["Psalms 51"]);
    let panel = &view.panels[0];
    let found = texts(panel, "3");
    assert!(found[0].starts_with("חָ"), "{found:?}");
    assert!(found[1].starts_with("Be gracious unto me"), "{found:?}");
    assert!(found[2].starts_with("Have mercy upon me"), "{found:?}");
    assert_eq!(headings(panel, "3"), ["", "", "1"]);
    assert_eq!(headings(panel, "1–2"), ["", "", "Title"]);
    assert!(texts(panel, "1–2")[2].starts_with("To the chief"));
    let directions: Vec<_> = passages(panel, "3").map(|p| p.right_to_left).collect();
    assert_eq!(directions, [true, false, false]);
    assert_eq!(view.notices, ["Psalms isn't in SBLGNT."]);
}

#[test]
fn a_verse_from_another_chapter_says_so() {
    let mut session = session(&["kjv", "jps1917"]);
    open_book(&mut session, "Genesis");
    let view = go_to(&mut session, 0, 30);
    let panel = &view.panels[0];
    assert_eq!(panel.rows.len(), 55);
    assert_eq!(headings(panel, "54"), ["", ""]);
    assert_eq!(headings(panel, "55"), ["", "32:1"]);
    assert!(texts(panel, "55")[1].contains("Laban"));
}

#[test]
fn editions_can_be_interlined_from_the_list() {
    let mut session = session(&["leningrad"]);
    let view = session.view();
    let line = |name: &str| view.editions.iter().position(|e| e.name == name).unwrap();
    let place = |session: &mut Session, name: &str, placement| {
        let edition = line(name);
        act(session, Action::Place { edition, placement })
    };
    assert_eq!(view.placements, ["Not shown", "Column 1", "New column"]);
    let shown = place(&mut session, "JPS 1917", 1);
    let panel = &shown.panels[0];
    assert_eq!(panel.headings.len(), 1);
    let editions: Vec<_> = panel.rows[0].cells[0].iter().map(|p| &*p.heading).collect();
    assert_eq!(editions, ["Leningrad", "JPS 1917"]);
    place(&mut session, "JPS 1917", 0);
    let shown = place(&mut session, "Leningrad Codex", 0);
    assert_eq!(shown.panels.len(), 0);
    assert_eq!(shown.notices.len(), 1);
}

#[test]
fn arrangements_change_the_list_but_not_the_page() {
    let mut session = session(&["swete"]);
    assert_eq!(session.view().arrangement, None);
    let view = arrange(&mut session, 3);
    assert_eq!(view.arrangement, Some(3));
    assert_eq!(view.books[0].name, "Old Testament");
    assert_eq!(titles(&open_book(&mut session, "Esther")), ["Esther A"]);
    assert_eq!(titles(&arrange(&mut session, 1)), ["Greek Esther A"]);
}

#[test]
fn a_chapter_that_an_edition_lacks_is_mentioned() {
    let mut session = session(&["swete", "jps1917"]);
    arrange(&mut session, 3);
    let view = open_book(&mut session, "Esther");
    assert_eq!(view.notices, ["Esther A isn't in JPS 1917."]);
    let view = act(&mut session, Action::Next);
    assert_eq!(titles(&view), ["Esther 1"]);
    assert_eq!(view.notices.len(), 0);
}

#[test]
fn the_arrangement_decides_whether_psalm_151_is_a_psalm() {
    let mut session = session(&["jps1917", "swete"]);
    let names = |view: &View| -> Vec<_> { view.books.iter().map(|line| line.name).collect() };
    for arrangement in 0..3 {
        let names = names(&arrange(&mut session, arrangement));
        assert_eq!(names.iter().filter(|name| **name == "Psalm 151").count(), 1);
        for panel in open_book(&mut session, "Psalms").panels {
            assert_eq!(panel.chapters.len(), 150);
        }
        go_to(&mut session, 0, 149);
        let view = act(&mut session, Action::Next);
        assert_eq!(names[view.open_book.unwrap()], "Proverbs");
        let view = open_book(&mut session, "Psalm 151");
        assert_eq!(titles(&view), ["Psalm 151"]);
    }

    // Still open, it becomes the last psalm.
    let view = arrange(&mut session, 3);
    assert_eq!(titles(&view), ["Psalms 151"]);
    let names = names(&view);
    assert!(!names.contains(&"Psalm 151"));
    let open = view.open_book.unwrap();
    assert_eq!(names[open..open + 2], ["Psalms", "Job"]);
    assert_eq!(view.notices, ["Psalms 151 isn't in JPS 1917."]);
    // Reached from either side, though the leading edition lacks it.
    let view = act(&mut session, Action::Previous);
    assert_eq!(titles(&view), ["Psalms 150"]);
    let view = act(&mut session, Action::Next);
    assert_eq!(titles(&view), ["Psalms 151"]);
    let panel = &view.panels[0];
    assert_eq!((panel.chapter, panel.chapters.len()), (Some(150), 151));
    assert!(texts(panel, "1")[0].starts_with("Οὗτος ὁ ψαλμὸς"));
    act(&mut session, Action::Next);
    let view = act(&mut session, Action::Previous);
    assert_eq!(titles(&view), ["Psalms 151"]);
    // And apart again elsewhere.
    assert_eq!(titles(&arrange(&mut session, 0)), ["Psalm 151"]);
}

#[test]
fn daniel_is_titled_as_each_tradition_has_it() {
    let mut session = session(&["kjv", "swete"]);
    arrange(&mut session, 2);
    let view = open_book(&mut session, "Daniel");
    assert_eq!(titles(&view), ["Daniel 1", "Daniel 1 – Greek Daniel"]);
    let view = go_to(&mut session, 0, 13);
    assert_eq!(titles(&view), ["Daniel 13", "Daniel 13"]);
    let view = arrange(&mut session, 3);
    assert_eq!(titles(&view), ["Susanna", "Susanna"]);
    assert_eq!(view.panels[0].chapter, Some(0));
    let view = arrange(&mut session, 1);
    assert_eq!(titles(&view), ["Susanna", "Susanna"]);
    for panel in &view.panels {
        assert_ne!(texts(panel, "1")[0], "");
    }
}

#[test]
fn positions_that_do_not_exist_are_ignored() {
    let mut session = session(&["jps1917"]);
    let before = titles(&session.view()).join("");
    for action in [
        Action::Arrange { arrangement: 99 },
        Action::OpenBook { line: 999 },
        Action::GoTo {
            panel: 9,
            chapter: 0,
        },
        Action::GoTo {
            panel: 0,
            chapter: 999,
        },
        Action::Place {
            edition: 99,
            placement: 0,
        },
        Action::Place {
            edition: 0,
            placement: 99,
        },
        Action::MoveColumnLeft { column: 0 },
        Action::MoveColumnLeft { column: 99 },
    ] {
        assert_eq!(titles(&act(&mut session, action)), [&*before], "{action:?}");
    }
}

#[test]
fn the_page_can_name_every_action() {
    for json in [
        r#"{"kind":"show"}"#,
        r#"{"kind":"arrange","arrangement":1}"#,
        r#"{"kind":"open-book","line":1}"#,
        r#"{"kind":"go-to","panel":0,"chapter":1}"#,
        r#"{"kind":"previous"}"#,
        r#"{"kind":"next"}"#,
        r#"{"kind":"retry"}"#,
        r#"{"kind":"place","edition":0,"placement":1}"#,
        r#"{"kind":"move-column-left","column":1}"#,
    ] {
        serde_json::from_str::<Action>(json).unwrap();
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
    let mut session = session(&online);
    for book in ["Genesis", "Nehemiah", "Psalm 151", "John"] {
        let view = open_book(&mut session, book);
        assert!(!view.can_retry, "{book}");
        for panel in &view.panels {
            for text in texts(panel, "1") {
                assert!(!text.is_empty(), "{book} in {:?}", panel.headings);
            }
        }
    }
}
