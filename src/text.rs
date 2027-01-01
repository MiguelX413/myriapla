//! The format of text files: a reference, a tab and a verse on each line.

use crate::book::Book;
use crate::reference::{Locator, Reference, ReferenceError};
use std::collections::HashSet;
use std::fmt;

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

#[cfg(test)]
mod tests {
    use super::*;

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
