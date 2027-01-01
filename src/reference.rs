//! Verse references as an edition prints them.

use crate::book::{Book, UnknownBook};
use std::fmt;
use std::str::FromStr;

/// Highest chapter or verse number accepted. It bounds how far a range in a
/// versification file can expand.
pub const MAX_NUMBER: u16 = 999;

/// One level of a reference, such as a chapter or a verse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    /// `35`, or `35a` where the edition itself prints the letter, as Swete does
    /// in 3 Kingdoms 2. A portion of a verse is [`Locator::part`] instead.
    Number(u16, Option<char>),
    /// A lettered chapter, such as Addition `A` to Esther.
    Letter(char),
    /// A psalm heading that the edition leaves unnumbered.
    Title,
    /// Text before the first chapter, as in Sirach.
    Prologue,
}

/// A place within a book.
///
/// Most books use chapter and verse, but the number of levels isn't fixed: the
/// Gospel of Thomas is cited by saying alone.
///
/// There is deliberately no ordering. Editions reorder verses, so the order
/// comes from the edition and not from the numbers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Locator {
    labels: Vec<Label>,
    part: Option<char>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reference {
    pub book: Book,
    pub locator: Locator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReferenceError {
    Book(UnknownBook),
    MissingLocator,
    Label(String),
    Part(String),
}

impl Locator {
    /// The levels from widest to narrowest. Never empty.
    #[must_use]
    pub fn labels(&self) -> &[Label] {
        &self.labels
    }

    /// `a` in `13:6!a`, the first portion of verse 6.
    #[must_use]
    pub fn part(&self) -> Option<char> {
        self.part
    }

    pub(crate) fn with_last(&self, last: Label) -> Self {
        let mut labels = self.labels.clone();
        labels.pop();
        labels.push(last);
        Self { labels, part: None }
    }
}

impl FromStr for Label {
    type Err = ReferenceError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let error = || ReferenceError::Label(s.to_owned());
        match s {
            "title" => return Ok(Label::Title),
            "prologue" => return Ok(Label::Prologue),
            _ => {}
        }
        if let [letter @ b'A'..=b'Z'] = s.as_bytes() {
            return Ok(Label::Letter(char::from(*letter)));
        }
        let (digits, suffix) = match s.as_bytes() {
            [.., letter @ b'a'..=b'z'] => (&s[..s.len() - 1], Some(char::from(*letter))),
            _ => (s, None),
        };
        // `u16::from_str` would also accept "+1".
        if digits.is_empty()
            || digits.starts_with('0')
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(error());
        }
        match digits.parse() {
            Ok(number) if number <= MAX_NUMBER => Ok(Label::Number(number, suffix)),
            _ => Err(error()),
        }
    }
}

impl FromStr for Locator {
    type Err = ReferenceError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (labels, part) = match s.split_once('!') {
            None => (s, None),
            Some((labels, part)) => match part.as_bytes() {
                [letter @ b'a'..=b'z'] => (labels, Some(char::from(*letter))),
                _ => return Err(ReferenceError::Part(part.to_owned())),
            },
        };
        let labels = labels
            .split(':')
            .map(str::parse)
            .collect::<Result<_, _>>()?;
        Ok(Self { labels, part })
    }
}

impl FromStr for Reference {
    type Err = ReferenceError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (book, locator) = s.split_once(' ').ok_or(ReferenceError::MissingLocator)?;
        Ok(Self {
            book: book.parse().map_err(ReferenceError::Book)?,
            locator: locator.parse()?,
        })
    }
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Label::Number(number, None) => write!(f, "{number}"),
            Label::Number(number, Some(suffix)) => write!(f, "{number}{suffix}"),
            Label::Letter(letter) => write!(f, "{letter}"),
            Label::Title => f.write_str("title"),
            Label::Prologue => f.write_str("prologue"),
        }
    }
}

impl fmt::Display for Locator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, label) in self.labels.iter().enumerate() {
            if i > 0 {
                f.write_str(":")?;
            }
            write!(f, "{label}")?;
        }
        match self.part {
            Some(part) => write!(f, "!{part}"),
            None => Ok(()),
        }
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.book, self.locator)
    }
}

impl fmt::Display for ReferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReferenceError::Book(error) => error.fmt(f),
            ReferenceError::MissingLocator => f.write_str("expected a book code and a verse"),
            ReferenceError::Label(label) => write!(f, "invalid chapter or verse {label:?}"),
            ReferenceError::Part(part) => write!(f, "invalid verse part {part:?}"),
        }
    }
}

impl std::error::Error for ReferenceError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_print_as_they_were_written() {
        for text in [
            "PSA 51:3",
            "PSA 51:title",
            "PSA 13:6!a",
            "ESG A:1",
            "1KI 2:35a",
            "1KI 2:35a!b",
            "SIR prologue:1",
            "JHN 3",
            "PSA 999:999",
        ] {
            let reference: Reference = text.parse().unwrap();
            assert_eq!(reference.to_string(), text);
        }
    }

    #[test]
    fn a_printed_letter_differs_from_a_verse_part() {
        let printed: Locator = "2:35a".parse().unwrap();
        let part: Locator = "2:35!a".parse().unwrap();
        assert_ne!(printed, part);
        assert_eq!(printed.part(), None);
        assert_eq!(part.part(), Some('a'));
    }

    #[test]
    fn malformed_references_are_rejected() {
        for text in [
            "",
            "PSA",
            "PSA ",
            "PSA 51:",
            "PSA :3",
            "PSA 51::3",
            "PSA 0",
            "PSA 051",
            "PSA +1",
            "PSA 1000",
            "PSA 99999999999",
            "PSA 51:3!",
            "PSA 51:3!ab",
            "PSA 51:3!a!b",
            "PSA 51:3ab",
            "PSA 51:a",
            "PSA AB",
            "PSA 51:3 ",
            "PSA  51:3",
            "psa 51:3",
            "PSA 5é",
            "PSA ٣",
        ] {
            assert!(text.parse::<Reference>().is_err(), "accepted {text:?}");
        }
    }
}
