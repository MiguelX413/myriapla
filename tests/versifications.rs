//! Checks the versification files that come with the program against the texts.

use myriapla::arrangement::Arrangement;
use myriapla::book::Book;
use myriapla::files::{Editions, load_versifications, read};
use myriapla::library::Edition;
use myriapla::versification::{PassageId, Versification, Versifications};
use std::collections::HashSet;
use std::path::Path;

fn shipped() -> (Editions, Versifications) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    let editions = Editions::load(&[data.join("editions")]);
    let (versifications, problems) =
        load_versifications(&[data.join("versifications")], &editions.editions);
    assert_eq!(problems, []);
    (editions, versifications)
}

fn tanakh() -> impl Iterator<Item = Book> {
    Arrangement::Tanakh
        .entries()
        .into_iter()
        .map(|entry| entry.books[0])
}

/// The books with files for the Septuagint so far.
const SEPTUAGINT: [Book; 4] = [
    Book::Genesis,
    Book::Psalms,
    Book::GreekEsther,
    Book::Jeremiah,
];

fn text(edition: &Edition, book: Book) -> String {
    read(&edition.folder.join(format!("{book}.txt")))
        .unwrap()
        .text
}

/// The references in an edition's text.
fn printed(edition: &Edition, book: Book) -> Vec<String> {
    text(edition, book)
        .lines()
        .map(|line| line.split_once('\t').unwrap().0[4..].to_owned())
        .collect()
}

/// The references in its versification file.
fn listed(versifications: &Versifications, edition: &Edition, book: Book) -> Vec<String> {
    versifications
        .of(edition, book)
        .unwrap_or_else(|| panic!("{} {book}", edition.id))
        .verses()
        .iter()
        .map(|verse| verse.locator.to_string())
        .collect()
}

#[test]
fn every_verse_of_the_texts_is_in_the_files() {
    let (editions, versifications) = shipped();
    let swete = editions.by_id("swete").unwrap();
    for id in ["leningrad", "jps1917", "kjv"] {
        let edition = editions.by_id(id).unwrap();
        for book in tanakh() {
            assert!(
                printed(edition, book) == listed(&versifications, edition, book),
                "{id} {book}"
            );
        }
    }
    for book in SEPTUAGINT {
        let mut printed = printed(swete, book);
        // Its text has Psalm 151 in the same file, but it counts as another book.
        printed.retain(|verse| !verse.starts_with("151:"));
        assert!(
            printed == listed(&versifications, swete, book),
            "swete {book}"
        );
    }
}

/// The verses that share a passage with this one.
fn matches(from: &Versification, verse: &str, to: &Versification) -> Vec<String> {
    let verse = from
        .verses()
        .iter()
        .find(|found| found.locator.to_string() == verse)
        .unwrap();
    let passages: HashSet<&PassageId> = verse.passages.iter().collect();
    to.verses()
        .iter()
        .filter(|found| found.passages.iter().any(|found| passages.contains(found)))
        .map(|found| found.locator.to_string())
        .collect()
}

#[test]
fn known_differences_are_matched() {
    let (editions, versifications) = shipped();
    for (from, reference, to, expected) in [
        ("kjv", "GEN 31:55", "jps1917", &["32:1"][..]),
        ("kjv", "EXO 20:15", "miqra", &["20:13"]),
        ("kjv", "EXO 20:15", "leningrad", &["20:15"]),
        ("leningrad", "DEU 5:21", "jps1917", &["5:18"]),
        ("kjv", "NUM 26:1", "jps1917", &["25:19", "26:1"]),
        ("kjv", "NUM 26:1", "miqra", &["26:1"]),
        ("kjv", "1SA 19:2", "jps1917", &["19:1", "19:2"]),
        ("kjv", "1KI 18:33", "jps1917", &["18:33", "18:34"]),
        ("kjv", "NEH 7:68", "jps1917", &["7:68"]),
        ("kjv", "NEH 7:68", "miqra", &[]),
        ("kjv", "NEH 7:69", "miqra", &["7:68"]),
        ("kjv", "PSA 51:title", "jps1917", &["51:1", "51:2"]),
        ("jps1917", "PSA 13:6", "kjv", &["13:5", "13:6"]),
        ("jps1917", "PSA 23:1", "kjv", &["23:title", "23:1"]),
        ("kjv", "ISA 64:1", "jps1917", &["63:19"]),
        ("jps1917", "JOL 3:1", "web", &["2:28"]),
        ("kjv", "MAL 4:1", "koren", &["3:19"]),
        ("kjv", "PSA 51:1", "swete", &["50:3"]),
        ("kjv", "PSA 23:1", "brenton-english", &["22:1"]),
        ("miqra", "PSA 10:1", "swete", &["9:22"]),
        ("brenton-greek", "PSA 113:9", "miqra", &["115:1"]),
        ("miqra", "PSA 116:10", "swete", &["115:1"]),
        ("miqra", "PSA 147:12", "brenton-greek", &["147:1"]),
        ("miqra", "PSA 145:13", "swete", &["144:13"]),
        ("swete", "JER 26:2", "kjv", &["46:2"]),
        ("kjv", "JER 31:31", "swete", &["38:31"]),
        ("swete", "JER 29:8", "brenton-greek", &["30:1"]),
        ("miqra", "JER 33:14", "swete", &[]),
        ("swete", "GEN 32:1", "kjv", &["32:1"]),
        ("brenton-english", "GEN 35:22", "swete", &["35:21", "35:22"]),
    ] {
        let (code, verse) = reference.split_once(' ').unwrap();
        let of = |id| {
            let edition = editions.by_id(id).unwrap();
            versifications.of(edition, code.parse().unwrap()).unwrap()
        };
        assert_eq!(
            matches(of(from), verse, of(to)),
            expected,
            "{from} {reference} in {to}"
        );
    }
}

/// Whichever edition leads, going through its chapters shows all of the others.
#[test]
fn no_verse_is_left_out() {
    let (editions, versifications) = shipped();
    let check = &|lead: &str, other: &str| {
        for book in tanakh() {
            // The Septuagint has files for some books only.
            let of = |id| {
                let edition = editions.by_id(id).unwrap();
                let greek = (book == Book::Esther).then_some(Book::GreekEsther);
                let of_greek = greek.and_then(|book| versifications.of(edition, book));
                of_greek.or_else(|| versifications.of(edition, book))
            };
            let (Some(lead_file), Some(other_file)) = (of(lead), of(other)) else {
                let septuagint = |id: &str| id == "swete" || id.starts_with("brenton");
                assert!(
                    septuagint(lead) || septuagint(other),
                    "{lead} {other} {book}"
                );
                continue;
            };
            let mut chapters: Vec<_> = lead_file
                .verses()
                .iter()
                .map(|verse| verse.locator.labels()[0])
                .collect();
            chapters.dedup();
            let shown: HashSet<_> = chapters
                .iter()
                .flat_map(|chapter| lead_file.matching(*chapter, other_file))
                .map(|verse| (&verse.locator, verse.nth))
                .collect();
            let all = other_file.verses().len();
            assert_eq!(shown.len(), all, "{other} {book} beside {lead}");
        }
    };
    std::thread::scope(|scope| {
        for (lead, other) in [
            ("kjv", "jps1917"),
            ("jps1917", "kjv"),
            ("miqra", "kjv"),
            ("leningrad", "miqra"),
            ("kjv", "swete"),
            ("swete", "kjv"),
            ("miqra", "brenton-greek"),
            ("brenton-greek", "miqra"),
            ("swete", "brenton-english"),
            ("brenton-english", "swete"),
        ] {
            scope.spawn(move || check(lead, other));
        }
    });
}

#[test]
fn files_that_cannot_be_used_are_reported() {
    let folder = std::env::temp_dir().join(format!("myriapla-{}", std::process::id()));
    let write = |path: &str, text: &str| {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "editions/a/edition.toml",
        "name = 'A'\nlanguage = 'en'\nlicence = 'L'\nnumbering = 'n'",
    );
    write("passages/GEN.txt", "passages GEN\n1:1-3");
    write("passages/EXO.txt", "passages LEV\n1:1");
    write(
        "n/GEN.txt",
        "versification n\nbook GEN\npassages GEN\n1:1 = 1:1",
    );
    write("n/LEV.txt", "versification other\nbook LEV\npassages LEV");
    let editions = Editions::load(&[folder.join("editions")]);
    let (versifications, problems) =
        load_versifications(std::slice::from_ref(&folder), &editions.editions);
    std::fs::remove_dir_all(&folder).unwrap();
    let messages: Vec<_> = problems.iter().map(|(_, error)| error.as_str()).collect();
    assert_eq!(
        messages,
        [
            "is about LEV, so it should be named LEV.txt",
            "passage GEN 1:2 is neither covered nor marked as lacking, and 1 more problem",
            "expected \"versification n\"",
        ]
    );
    assert!(
        versifications
            .of(&editions.editions[0], Book::Genesis)
            .is_none()
    );
}
