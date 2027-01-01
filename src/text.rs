//! Editions built into the program, and the format of their texts.

use crate::book::Book;
use crate::reference::{Locator, Reference, ReferenceError};
use std::collections::HashSet;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    Hebrew,
    Greek,
    English,
}

/// An edition that is built into the program.
#[derive(Debug)]
pub struct IncludedEdition {
    /// Short name, also the directory under `data/texts`.
    pub id: &'static str,
    pub name: &'static str,
    pub language: Language,
    pub licence: &'static str,
    /// The unparsed text of each book, by USFM code.
    books: &'static [(&'static str, &'static str)],
}

/// One book of an edition, in the edition's own order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookText {
    pub book: Book,
    pub verses: Vec<VerseText>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerseText {
    pub locator: Locator,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextError {
    /// Counted from 1.
    pub line: usize,
    pub kind: TextErrorKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextErrorKind {
    MissingTab,
    Reference(ReferenceError),
    NoText,
    Repeated(Reference),
}

impl IncludedEdition {
    /// Lists the books in this edition.
    ///
    /// # Panics
    /// Panics while iterating if an included book code is unknown.
    pub fn books(&self) -> impl Iterator<Item = Book> {
        self.books
            .iter()
            .map(|(code, _)| code.parse().expect("included texts use known codes"))
    }

    /// The text of a book, or `None` if the edition doesn't have it.
    ///
    /// # Panics
    /// Panics if the included book text is invalid.
    #[must_use]
    pub fn text(&self, book: Book) -> Option<BookText> {
        let (_, text) = self.books.iter().find(|(code, _)| *code == book.code())?;
        let mut books = parse(text).expect("included texts are valid");
        // Each file has exactly one book, as the tests check.
        books.pop()
    }
}

/// Reads lines of a reference, a tab and the verse's text.
///
/// Blank lines are ignored. Books are returned in order of first appearance.
///
/// # Errors
/// Returns the line and cause of a missing tab, invalid reference, empty verse, or repeated reference.
pub fn parse(text: &str) -> Result<Vec<BookText>, TextError> {
    let mut books: Vec<BookText> = Vec::new();
    let mut seen = HashSet::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fail = |kind| TextError {
            line: index + 1,
            kind,
        };
        let (reference, text) = line
            .split_once('\t')
            .ok_or(fail(TextErrorKind::MissingTab))?;
        let reference: Reference = reference
            .trim()
            .parse()
            .map_err(|error| fail(TextErrorKind::Reference(error)))?;
        let text = text.trim();
        if text.is_empty() {
            return Err(fail(TextErrorKind::NoText));
        }
        if !seen.insert(reference.clone()) {
            return Err(fail(TextErrorKind::Repeated(reference)));
        }
        let Reference { book, locator } = reference;
        let verse = VerseText {
            locator,
            text: text.to_owned(),
        };
        match books.iter_mut().find(|found| found.book == book) {
            Some(found) => found.verses.push(verse),
            None => books.push(BookText {
                book,
                verses: vec![verse],
            }),
        }
    }
    Ok(books)
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            TextErrorKind::MissingTab => f.write_str("expected a tab after the reference"),
            TextErrorKind::Reference(error) => error.fmt(f),
            TextErrorKind::NoText => f.write_str("the verse has no text"),
            TextErrorKind::Repeated(reference) => write!(f, "{reference} appears twice"),
        }
    }
}

impl std::error::Error for TextError {}

macro_rules! edition {
    ($id:literal, $name:literal, $language:ident, $licence:literal, [$($code:literal),* $(,)?]) => {
        IncludedEdition {
            id: $id,
            name: $name,
            language: Language::$language,
            licence: $licence,
            books: &[$((
                $code,
                include_str!(concat!("../data/texts/", $id, "/", $code, ".txt")),
            )),*],
        }
    };
}

/// The included editions. `data/texts/README.md` gives their sources.
pub const INCLUDED: &[IncludedEdition] = &[
    edition!(
        "leningrad",
        "Leningrad Codex",
        Hebrew,
        "Public domain",
        [
            "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI",
            "1CH", "2CH", "EZR", "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER",
            "LAM", "EZK", "DAN", "HOS", "JOL", "AMO", "OBA", "JON", "MIC", "NAM", "HAB", "ZEP",
            "HAG", "ZEC", "MAL"
        ]
    ),
    edition!(
        "swete",
        "Septuagint (Swete)",
        Greek,
        "GPLv3",
        [
            "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI",
            "1CH", "2CH", "EZR", "NEH", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER", "LAM",
            "EZK", "HOS", "JOL", "AMO", "OBA", "JON", "MIC", "NAM", "HAB", "ZEP", "HAG", "ZEC",
            "MAL", "TOB", "JDT", "ESG", "WIS", "SIR", "BAR", "LJE", "SUS", "BEL", "DAG", "1MA",
            "2MA", "3MA", "4MA", "1ES"
        ]
    ),
    edition!(
        "swete-second",
        "Septuagint (Swete), second texts",
        Greek,
        "GPLv3",
        ["TOB", "SUS", "BEL", "DAG"]
    ),
    edition!(
        "sblgnt",
        "SBL Greek New Testament",
        Greek,
        "CC BY 4.0",
        [
            "MAT", "MRK", "LUK", "JHN", "ACT", "ROM", "1CO", "2CO", "GAL", "EPH", "PHP", "COL",
            "1TH", "2TH", "1TI", "2TI", "TIT", "PHM", "HEB", "JAS", "1PE", "2PE", "1JN", "2JN",
            "3JN", "JUD", "REV"
        ]
    ),
    edition!(
        "kjv",
        "King James Version",
        English,
        "Public domain",
        [
            "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI",
            "1CH", "2CH", "EZR", "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER",
            "LAM", "EZK", "DAN", "HOS", "JOL", "AMO", "OBA", "JON", "MIC", "NAM", "HAB", "ZEP",
            "HAG", "ZEC", "MAL", "TOB", "JDT", "ESG", "WIS", "SIR", "BAR", "S3Y", "SUS", "BEL",
            "1MA", "2MA", "1ES", "2ES", "MAN", "MAT", "MRK", "LUK", "JHN", "ACT", "ROM", "1CO",
            "2CO", "GAL", "EPH", "PHP", "COL", "1TH", "2TH", "1TI", "2TI", "TIT", "PHM", "HEB",
            "JAS", "1PE", "2PE", "1JN", "2JN", "3JN", "JUD", "REV"
        ]
    ),
    edition!(
        "jps1917",
        "JPS 1917",
        English,
        "Public domain",
        [
            "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI",
            "1CH", "2CH", "EZR", "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER",
            "LAM", "EZK", "DAN", "HOS", "JOL", "AMO", "OBA", "JON", "MIC", "NAM", "HAB", "ZEP",
            "HAG", "ZEC", "MAL"
        ]
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn edition(id: &str) -> &'static IncludedEdition {
        INCLUDED.iter().find(|edition| edition.id == id).unwrap()
    }

    fn verse(id: &str, reference: &str) -> Option<String> {
        let Reference { book, locator } = reference.parse().unwrap();
        let text = edition(id).text(book)?;
        text.verses
            .into_iter()
            .find(|verse| verse.locator == locator)
            .map(|verse| verse.text)
    }

    #[test]
    fn every_included_file_is_valid_and_complete() {
        for (id, books, verses) in [
            ("leningrad", 39, 23213),
            ("swete", 52, 28558),
            ("swete-second", 4, 725),
            ("sblgnt", 27, 7927),
            ("kjv", 80, 36941),
            ("jps1917", 39, 23208),
        ] {
            let edition = edition(id);
            let mut count = 0;
            for (code, text) in edition.books {
                let parsed = parse(text).unwrap_or_else(|error| panic!("{id} {code}: {error}"));
                assert_eq!(parsed.len(), 1, "{id} {code}");
                assert_eq!(parsed[0].book.code(), *code);
                count += parsed[0].verses.len();
            }
            assert_eq!((edition.books().count(), count), (books, verses), "{id}");
        }
        assert_eq!(INCLUDED.len(), 6);
    }

    #[test]
    fn each_edition_keeps_its_own_numbering() {
        let starts = |id, reference, start: &str| {
            let text = verse(id, reference).unwrap();
            assert!(text.starts_with(start), "{id} {reference}: {text}");
        };
        starts("kjv", "PSA 51:1", "Have mercy upon me, O God");
        starts("jps1917", "PSA 51:3", "Be gracious unto me, O God");
        starts("jps1917", "PSA 70:1", "For the Leader");
        starts("jps1917", "PSA 70:2", "O God, to deliver me");
        starts("jps1917", "PSA 70:6", "But I am poor and needy");
        starts("swete", "PSA 50:3", "Ἐλέησόν με, ὁ θεός");
        starts("kjv", "PSA 51:title", "To the chief Musician");
        starts("kjv", "JER 46:2", "Against Egypt");
        starts("swete", "JER 26:2", "Τῇ Αἰγύπτῳ");
        starts("swete", "1KI 12:24a", "Καὶ ὁ βασιλεὺς Σαλωμὼν");
        starts("swete", "ESG A:1", "ΕΤΟΥΣ δευτέρου");
        starts("swete", "ESG 1:1", "Καὶ ἐγένετο μετὰ τοὺς λόγους");
        starts("swete", "SIR prologue:1", "ΠΟΛΛΩΝ");
    }

    #[test]
    fn swetes_second_texts_differ_from_the_first() {
        for book in edition("swete-second").books() {
            assert_ne!(
                edition("swete-second").text(book),
                edition("swete").text(book),
                "{book}"
            );
        }
    }

    #[test]
    fn absent_verses_and_books_stay_absent() {
        assert_eq!(verse("sblgnt", "MAT 17:21"), None);
        assert!(verse("kjv", "MAT 17:21").is_some());
        assert_eq!(edition("jps1917").text(Book::Matthew), None);
    }

    #[test]
    fn written_and_read_forms_are_both_kept() {
        let text = verse("leningrad", "ZEP 2:7").unwrap();
        assert!(text.contains('(') && text.contains('['), "{text}");
    }

    #[test]
    fn several_books_and_windows_lines_are_accepted() {
        let books = parse("PSA 1:1\tone\r\n\r\nJOB 1:1\ttwo\r\nPSA 1:2\tthree\r\n").unwrap();
        let counts: Vec<_> = books
            .iter()
            .map(|text| (text.book, text.verses.len()))
            .collect();
        assert_eq!(counts, [(Book::Psalms, 2), (Book::Job, 1)]);
        assert_eq!(books[0].verses[1].text, "three");
    }

    #[test]
    fn mistakes_are_reported_with_their_line() {
        for (text, message) in [
            ("PSA 1:1 one", "line 1: expected a tab after the reference"),
            (
                "PSA 1:1\tone\nPSA 1:1\ttwo",
                "line 2: PSA 1:1 appears twice",
            ),
            ("\nPSA 1:1\t ", "line 2: the verse has no text"),
            ("XXX 1:1\tone", "line 1: unknown book code \"XXX\""),
        ] {
            assert_eq!(parse(text).unwrap_err().to_string(), message);
        }
    }
}
