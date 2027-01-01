//! Checks the editions that come with the program.

use myriapla::arrangement::Arrangement;
use myriapla::book::Book;
use myriapla::files::{Editions, read, read_texts};
use myriapla::library::{Contents, Edition, Location, Request, Source, Verse};
use myriapla::reference::Label;
use std::fs;
use std::path::{Path, PathBuf};

fn shipped() -> Editions {
    Editions::load(&[Path::new(env!("CARGO_MANIFEST_DIR")).join("data/editions")])
}

fn contents(edition: &Edition) -> Contents {
    match edition.contents() {
        Request::Ready(contents) => contents,
        Request::Fetch(Location::Texts(folder)) => {
            let documents = read_texts(&folder).unwrap();
            edition
                .parse_contents(&documents)
                .unwrap_or_else(|error| panic!("{}: {error}", edition.id))
        }
        Request::Fetch(location) => panic!("{location:?} is not on disk"),
    }
}

fn chapter(editions: &Editions, id: &str, book: Book, chapter: &str) -> Vec<Verse> {
    let edition = editions.by_id(id).unwrap();
    let chapter = chapter.parse().unwrap();
    let Ok(Location::File(path)) = edition.chapter(book, chapter) else {
        panic!("{id} is not on disk");
    };
    edition
        .parse_chapter(book, chapter, &[read(&path).unwrap()])
        .unwrap()
}

fn verse(editions: &Editions, id: &str, reference: &str) -> Option<String> {
    let (book, locator) = reference.split_once(' ').unwrap();
    let (number, label) = locator.split_once(':').unwrap();
    let label: Label = label.parse().unwrap();
    chapter(editions, id, book.parse().unwrap(), number)
        .into_iter()
        .find(|verse| verse.label == label)
        .map(|verse| verse.text)
}

#[test]
fn every_description_is_valid() {
    let shipped = shipped();
    assert!(shipped.problems.is_empty(), "{:?}", shipped.problems);
    let folders = fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/editions"))
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().path().is_dir())
        .count();
    assert_eq!(shipped.editions.len(), folders);
}

#[test]
fn every_text_is_valid_and_complete() {
    let shipped = shipped();
    let expected = [
        ("leningrad", 39, 23213),
        // 52 files, with Psalm 151 counted apart from Psalms.
        ("swete", 53, 28558),
        ("swete-second", 4, 725),
        ("sblgnt", 27, 7927),
        ("kjv", 80, 36941),
        ("jps1917", 39, 23208),
    ];
    for (id, books, verses) in expected {
        let edition = shipped.by_id(id).unwrap();
        let contents = contents(edition);
        let found = Book::ALL
            .iter()
            .filter(|book| contents.chapters(**book).is_some())
            .count();
        let lines: usize = read_texts(&edition.folder)
            .unwrap()
            .iter()
            .map(|document| document.text.lines().count())
            .sum();
        assert_eq!((found, lines), (books, verses), "{id}");
    }
    let with_files = shipped
        .editions
        .iter()
        .filter(|edition| edition.source == Source::Files);
    assert_eq!(with_files.count(), expected.len());
}

#[test]
fn hebrew_editions_have_the_whole_tanakh() {
    let shipped = shipped();
    for id in ["miqra", "leningrad"] {
        let contents = contents(shipped.by_id(id).unwrap());
        for entry in Arrangement::Tanakh.entries() {
            assert!(contents.chapters(entry.books[0]).is_some());
        }
        assert_eq!(contents.chapters(Book::Joel).unwrap().len(), 4);
        assert_eq!(contents.chapters(Book::Matthew), None);
    }
}

#[test]
fn each_edition_keeps_its_own_numbering() {
    let shipped = shipped();
    for (id, reference, start) in [
        ("kjv", "PSA 51:1", "Have mercy upon me, O God"),
        ("jps1917", "PSA 51:3", "Be gracious unto me, O God"),
        ("jps1917", "PSA 70:1", "For the Leader"),
        ("jps1917", "PSA 70:2", "O God, to deliver me"),
        ("jps1917", "PSA 70:6", "But I am poor and needy"),
        ("swete", "PSA 50:3", "Ἐλέησόν με, ὁ θεός"),
        ("kjv", "PSA 51:title", "To the chief Musician"),
        ("kjv", "JER 46:2", "Against Egypt"),
        ("swete", "JER 26:2", "Τῇ Αἰγύπτῳ"),
        ("swete", "1KI 12:24a", "Καὶ ὁ βασιλεὺς Σαλωμὼν"),
        ("swete", "ESG A:1", "ΕΤΟΥΣ δευτέρου"),
        ("swete", "ESG 1:1", "Καὶ ἐγένετο μετὰ τοὺς λόγους"),
        ("swete", "SIR prologue:1", "ΠΟΛΛΩΝ"),
    ] {
        let text = verse(&shipped, id, reference).unwrap();
        assert!(text.starts_with(start), "{id} {reference}: {text}");
    }
}

#[test]
fn absent_verses_and_written_forms_are_kept_as_they_are() {
    let shipped = shipped();
    assert_eq!(verse(&shipped, "sblgnt", "MAT 17:21"), None);
    assert!(verse(&shipped, "kjv", "MAT 17:21").is_some());
    let text = verse(&shipped, "leningrad", "ZEP 2:7").unwrap();
    assert!(text.contains('(') && text.contains('['), "{text}");
}

#[test]
fn swetes_second_texts_differ_from_the_first() {
    let shipped = shipped();
    for book in [Book::Tobit, Book::GreekDaniel, Book::Susanna, Book::Bel] {
        assert_ne!(
            chapter(&shipped, "swete", book, "1"),
            chapter(&shipped, "swete-second", book, "1"),
            "{book}"
        );
    }
}

/// A folder for one test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("myriapla-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_users_edition_replaces_a_shipped_one_and_mistakes_are_reported() {
    let folder = Folder::new("editions");
    let toml = |name: &str| format!("name = '{name}'\nlanguage = 'en'\nlicence = 'none'\n");
    folder.write("shipped/a/edition.toml", &toml("Shipped A"));
    folder.write("shipped/b/edition.toml", &toml("Shipped B"));
    folder.write(
        "user/a/edition.toml",
        &format!("\u{feff}{}", toml("User A")),
    );
    folder.write("user/b/edition.toml", "name = ");
    folder.write("user/unrelated/notes.txt", "");
    let found = Editions::load(&[
        folder.0.join("shipped"),
        folder.0.join("user"),
        folder.0.join("absent"),
    ]);
    let names: Vec<_> = found.editions.iter().map(|edition| &edition.name).collect();
    assert_eq!(names, ["Shipped B", "User A"]);
    assert_eq!(found.problems.len(), 1);
    assert!(found.problems[0].0.ends_with("user/b/edition.toml"));
}
