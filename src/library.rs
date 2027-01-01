//! The editions that can be read, and where their texts come from.
//!
//! This module builds addresses and reads responses but doesn't use the network,
//! so that it also works where requests are made differently, as in a browser.

use crate::book::Book::{
    self, Acts, Amos, Chronicles1, Chronicles2, Corinthians2, Daniel, Deuteronomy, Ecclesiastes,
    Esther, Exodus, Ezekiel, Ezra, Genesis, Habakkuk, Haggai, Hosea, Isaiah, Jeremiah, Job, Joel,
    John, John3, Jonah, Joshua, Judges, Kings1, Kings2, Lamentations, Leviticus, Malachi, Micah,
    Nahum, Nehemiah, Numbers, Obadiah, Proverbs, Psalms, Revelation, Ruth, Samuel1, Samuel2,
    SongOfSongs, Zechariah, Zephaniah,
};
use crate::reference::Label;
use crate::text::{INCLUDED, Language, VerseText};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::{self, Write};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The texts built into the program.
    Included,
    /// <https://www.sefaria.org>
    Sefaria,
    /// <https://bible.helloao.org>
    FreeUseBible,
}

impl Source {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Source::Included => "included",
            Source::Sefaria => "Sefaria",
            Source::FreeUseBible => "Free Use Bible API",
        }
    }
}

/// Editions whose verse numbers can be compared directly.
///
/// This stands in for versification files until those exist. Sharing a system was
/// checked by comparing which verse numbers each edition has in every chapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Numbering {
    /// Sefaria gives all its editions of the Tanakh the same numbers.
    Sefaria,
    /// The King James numbers, which later English Bibles and Greek New
    /// Testaments mostly keep.
    KingJames,
    /// Brenton's Septuagint, Greek and English.
    Brenton,
    /// Chapters that an edition divides in its own way.
    Own(&'static str),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Edition {
    /// Identifies the edition in saved settings, so it must not change.
    pub id: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    pub language: Language,
    pub licence: &'static str,
    pub source: Source,
    /// The source's own name for the edition.
    version: &'static str,
    numbering: Numbering,
    /// Chapters where the same number can mean a different verse than elsewhere
    /// in the numbering.
    exceptions: &'static [(Book, u16)],
}

impl Edition {
    #[must_use]
    pub fn by_id(id: &str) -> Option<&'static Edition> {
        EDITIONS.iter().find(|edition| edition.id == id)
    }

    #[must_use]
    pub fn numbering(&self, book: Book, chapter: u16) -> Numbering {
        if self.exceptions.contains(&(book, chapter)) {
            Numbering::Own(self.id)
        } else {
            self.numbering
        }
    }

    #[must_use]
    pub fn contents(&self) -> Request<Contents> {
        match self.source {
            Source::Included => Request::Ready(Contents(
                INCLUDED
                    .iter()
                    .filter(|included| included.id == self.version)
                    .flat_map(|included| included.books().map(move |book| (included, book)))
                    .filter_map(|(included, book)| {
                        let text = included.text(book)?;
                        let chapters = || text.verses.iter().filter_map(chapter);
                        Some((book, chapters().min()?..=chapters().max()?))
                    })
                    .collect(),
            )),
            Source::Sefaria => Request::Ready(Contents(
                SEFARIA_BOOKS
                    .iter()
                    .map(|&(book, _, chapters)| (book, 1..=chapters))
                    .collect(),
            )),
            Source::FreeUseBible => {
                Request::Fetch(format!("{FREE_USE_BIBLE}/{}/books.json", self.version))
            }
        }
    }

    /// The text of a chapter that the edition's [`Contents`] include.
    ///
    /// # Errors
    /// Returns [`ResponseError::NoText`] if the included chapter or Sefaria book is unavailable.
    pub fn chapter(&self, book: Book, number: u16) -> Result<Request<Vec<Verse>>, ResponseError> {
        match self.source {
            Source::Included => {
                let text = INCLUDED
                    .iter()
                    .find(|included| included.id == self.version)
                    .and_then(|included| included.text(book))
                    .ok_or(ResponseError::NoText)?;
                let verses: Vec<_> = text
                    .verses
                    .into_iter()
                    .filter(|verse| chapter(verse) == Some(number))
                    .filter_map(|verse| {
                        Some(Verse {
                            label: *verse.locator.labels().last()?,
                            text: verse.text,
                        })
                    })
                    .collect();
                if verses.is_empty() {
                    return Err(ResponseError::NoText);
                }
                Ok(Request::Ready(verses))
            }
            Source::Sefaria => {
                let (_, title, _) = SEFARIA_BOOKS
                    .iter()
                    .find(|(found, ..)| *found == book)
                    .ok_or(ResponseError::NoText)?;
                let language = match self.language {
                    Language::Hebrew => "hebrew",
                    Language::Greek => "greek",
                    Language::English => "english",
                };
                Ok(Request::Fetch(format!(
                    "https://www.sefaria.org/api/v3/texts/{}.{number}?version={}",
                    encode(title),
                    encode(&format!("{language}|{}", self.version)),
                )))
            }
            Source::FreeUseBible => Ok(Request::Fetch(format!(
                "{FREE_USE_BIBLE}/{}/{}/{number}.json",
                self.version,
                book.code()
            ))),
        }
    }

    /// Reads the response to a request from [`Edition::chapter`].
    ///
    /// # Errors
    /// Returns an error if the response is invalid, has no verses, or the source is included.
    pub fn parse_chapter(&self, book: Book, json: &str) -> Result<Vec<Verse>, ResponseError> {
        let verses = match self.source {
            Source::Included => return Err(ResponseError::NoText),
            Source::Sefaria => parse_sefaria(json, self.version)?,
            Source::FreeUseBible => {
                let titled = book == Psalms && self.numbering == Numbering::KingJames;
                parse_free_use_bible(json, titled)?
            }
        };
        if verses.is_empty() {
            return Err(ResponseError::NoText);
        }
        Ok(verses)
    }
}

/// What an edition needs in order to give its contents or a chapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request<T> {
    Ready(T),
    /// The address to fetch. The response is JSON.
    Fetch(String),
}

fn chapter(verse: &VerseText) -> Option<u16> {
    match verse.locator.labels() {
        [Label::Number(chapter, None), _] => Some(*chapter),
        _ => None,
    }
}

/// Which books an edition has, and their chapters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contents(HashMap<Book, RangeInclusive<u16>>);

impl Contents {
    #[must_use]
    pub fn chapters(&self, book: Book) -> Option<RangeInclusive<u16>> {
        self.0.get(&book).cloned()
    }

    /// Reads the response to a request from [`Edition::contents`]. Books the program
    /// doesn't know are left out.
    ///
    /// # Errors
    /// Returns an error if the JSON does not match the expected contents response.
    pub fn parse(json: &str) -> Result<Self, ResponseError> {
        #[derive(Deserialize)]
        struct Response {
            books: Vec<Entry>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Entry {
            id: String,
            first_chapter_number: u16,
            last_chapter_number: u16,
        }
        let response: Response = serde_json::from_str(json)?;
        Ok(Self(
            response
                .books
                .into_iter()
                .filter_map(|entry| {
                    let book = entry.id.parse().ok()?;
                    Some((book, entry.first_chapter_number..=entry.last_chapter_number))
                })
                .collect(),
        ))
    }
}

/// A verse of a chapter. An edition can repeat a number, as Brenton's does where
/// the Greek has additions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verse {
    pub label: Label,
    /// Lines of poetry are separated by line breaks.
    pub text: String,
}

#[derive(Debug)]
pub enum ResponseError {
    Json(serde_json::Error),
    /// The response is valid JSON but not what the service documents.
    Unexpected(&'static str),
    NoText,
}

impl fmt::Display for ResponseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResponseError::Json(error) => write!(f, "the response could not be read: {error}"),
            ResponseError::Unexpected(what) => {
                write!(f, "the response could not be read: {what}")
            }
            ResponseError::NoText => f.write_str("the service has no text for this chapter"),
        }
    }
}

impl std::error::Error for ResponseError {}

impl From<serde_json::Error> for ResponseError {
    fn from(error: serde_json::Error) -> Self {
        ResponseError::Json(error)
    }
}

fn parse_sefaria(json: &str, version: &str) -> Result<Vec<Verse>, ResponseError> {
    #[derive(Deserialize)]
    struct Response {
        versions: Vec<Version>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Version {
        version_title: String,
        text: Vec<String>,
    }
    let response: Response = serde_json::from_str(json)?;
    let found = response
        .versions
        .into_iter()
        .find(|found| found.version_title == version)
        .ok_or(ResponseError::NoText)?;
    let mut verses = Vec::new();
    for (index, html) in found.text.iter().enumerate() {
        let text = plain_text(html);
        // An empty entry holds the place of a verse the edition leaves out.
        if text.is_empty() {
            continue;
        }
        let number = u16::try_from(index + 1)
            .map_err(|_| ResponseError::Unexpected("the chapter has too many verses"))?;
        verses.push(Verse {
            label: Label::Number(number, None),
            text,
        });
    }
    Ok(verses)
}

/// With `titled`, the chapter is a psalm whose title comes before verse 1. Some
/// editions have the title marked as descriptive text at the start of verse 1.
fn parse_free_use_bible(json: &str, titled: bool) -> Result<Vec<Verse>, ResponseError> {
    #[derive(Deserialize)]
    struct Response {
        chapter: Chapter,
    }
    #[derive(Deserialize)]
    struct Chapter {
        content: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        #[serde(rename = "type")]
        kind: String,
        number: Option<u16>,
        #[serde(default)]
        content: Vec<Value>,
    }
    let response: Response = serde_json::from_str(json)?;
    let mut verses = Vec::new();
    for item in response.chapter.content {
        let label = match (item.kind.as_str(), item.number) {
            ("verse", Some(number)) => Label::Number(number, None),
            ("verse", None) => {
                return Err(ResponseError::Unexpected("a verse has no number"));
            }
            // The Berean Standard Bible has "Psalms 1–41" here, for the first of
            // the five books of Psalms.
            ("hebrew_subtitle", _)
                if item.content.iter().any(|piece| {
                    piece
                        .as_str()
                        .and_then(|words| words.strip_prefix("Psalms "))
                        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
                }) =>
            {
                continue;
            }
            ("hebrew_subtitle", _) => Label::Title,
            // Headings are the editors', and line breaks fall between verses.
            _ => continue,
        };
        let mut text = String::new();
        let mut title = String::new();
        let mut in_poem = false;
        for piece in &item.content {
            if let Some(words) = piece.as_str() {
                push_words(&mut text, words);
                in_poem = false;
            } else if let Some(words) = piece.get("text").and_then(Value::as_str) {
                if titled && label != Label::Title && piece.get("descriptive").is_some() {
                    // Elsewhere in a psalm it names the next stanza of Psalm 119.
                    if text.is_empty() {
                        push_words(&mut title, words);
                    }
                    continue;
                }
                let poem = piece.get("poem").is_some();
                // Each piece with a level of indentation is a line of its own.
                if poem && in_poem {
                    text.push('\n');
                }
                push_words(&mut text, words);
                in_poem = poem;
            } else if piece.get("lineBreak").is_some() {
                text.push('\n');
            }
            // What remains are footnote marks and headings within the verse.
        }
        for (label, text) in [(Label::Title, title), (label, text)] {
            // The King James Version's paragraph marks stop partway through Acts.
            let text = tidy(&text.replace('¶', ""));
            if !text.is_empty() {
                verses.push(Verse { label, text });
            }
        }
    }
    Ok(verses)
}

/// Adds the next piece of a verse. Pieces are split at notes and quotations, and
/// come without the space between them.
fn push_words(text: &mut String, words: &str) {
    let closes = |c: char| ",.;:!?)]’”—·\u{37e}\u{387}".contains(c);
    if !text.is_empty()
        && !text.ends_with(char::is_whitespace)
        && !text.ends_with(['(', '[', '“', '‘', '—'])
        && !words.starts_with(closes)
    {
        text.push(' ');
    }
    text.push_str(words);
}

/// Removes the HTML from a verse, and its footnotes with their marks.
fn plain_text(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    // The element being left out, and how many of its kind are open inside it.
    let mut skipping: Option<(&str, usize)> = None;
    while let Some(start) = rest.find(['<', '&']) {
        if skipping.is_none() {
            text.push_str(&rest[..start]);
        }
        rest = &rest[start..];
        let (tag, after) = if rest.starts_with('<') {
            match rest.find('>') {
                Some(end) => (&rest[1..end], &rest[end + 1..]),
                None => break,
            }
        } else {
            let (decoded, after) = entity(rest);
            if skipping.is_none() {
                text.push(decoded);
            }
            rest = after;
            continue;
        };
        rest = after;
        let closing = tag.starts_with('/');
        let name = tag
            .trim_start_matches('/')
            .split([' ', '/'])
            .next()
            .unwrap_or_default();
        match &mut skipping {
            Some((skipped, depth)) if *skipped == name => {
                if !closing {
                    *depth += 1;
                } else if *depth == 0 {
                    skipping = None;
                } else {
                    *depth -= 1;
                }
            }
            None if name == "br" => text.push('\n'),
            // "footnote", "footnote-marker" and "endFootnote". Some marks are only
            // raised letters, but a raised Hebrew letter belongs to the word.
            None if !closing
                && (tag.to_ascii_lowercase().contains("footnote")
                    || tag == "sup" && is_note_mark(rest)) =>
            {
                skipping = Some((name, 0));
            }
            Some(_) | None => {}
        }
    }
    if skipping.is_none() {
        text.push_str(rest);
    }
    tidy(&text)
}

/// Whether the element that `rest` begins inside holds a mark like `d` or `-a`.
fn is_note_mark(rest: &str) -> bool {
    let mark = rest.split('<').next().unwrap_or_default();
    matches!(mark.trim_start_matches('-').as_bytes(), [b'a'..=b'z'])
}

/// Decodes the character reference that `s` starts with. Anything else beginning
/// with `&` is kept as it is.
fn entity(s: &str) -> (char, &str) {
    let plain = ('&', &s[1..]);
    let Some(end) = s.find(';') else {
        return plain;
    };
    let name = &s[1..end];
    let decoded = match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        "thinsp" => Some('\u{2009}'),
        _ => name.strip_prefix('#').and_then(|number| {
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)
        }),
    };
    match decoded {
        Some(decoded) => (decoded, &s[end + 1..]),
        None => plain,
    }
}

/// Reduces runs of spaces to one and drops empty lines. Thin spaces, which set
/// off marks in Hebrew, are kept.
fn tidy(text: &str) -> String {
    let mut tidied = String::new();
    for line in text.lines() {
        let words = line
            .split([' ', '\t', '\u{a0}'])
            .filter(|word| !word.is_empty());
        let mut first = true;
        for word in words {
            if !first {
                tidied.push(' ');
            } else if !tidied.is_empty() {
                tidied.push('\n');
            }
            tidied.push_str(word);
            first = false;
        }
    }
    tidied
}

/// Percent-encodes everything but the characters that are always allowed.
fn encode(s: &str) -> String {
    let mut encoded = String::new();
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

const FREE_USE_BIBLE: &str = "https://bible.helloao.org/api";

macro_rules! sefaria {
    ($id:literal, $name:literal, $short:literal, $language:ident, $licence:literal, $version:literal) => {
        Edition {
            id: $id,
            name: $name,
            short_name: $short,
            language: Language::$language,
            licence: $licence,
            source: Source::Sefaria,
            version: $version,
            numbering: Numbering::Sefaria,
            exceptions: &[],
        }
    };
}

const SBLGNT: Edition = Edition {
    id: "sblgnt",
    name: "SBL Greek New Testament",
    short_name: "SBLGNT",
    language: Language::Greek,
    licence: "CC BY 4.0",
    // The Free Use Bible API's copy has lost letters and punctuation.
    source: Source::Included,
    version: "sblgnt",
    numbering: Numbering::KingJames,
    exceptions: &[
        (Acts, 19),
        (Corinthians2, 13),
        (John3, 1),
        (Revelation, 12),
        (Revelation, 13),
    ],
};

macro_rules! free_use_bible {
    ($id:literal, $name:literal, $short:literal, $language:ident, $licence:literal, $version:literal,
     $numbering:ident, $exceptions:expr) => {
        Edition {
            id: $id,
            name: $name,
            short_name: $short,
            language: Language::$language,
            licence: $licence,
            source: Source::FreeUseBible,
            version: $version,
            numbering: Numbering::$numbering,
            exceptions: $exceptions,
        }
    };
}

pub const EDITIONS: &[Edition] = &[
    sefaria!(
        "miqra",
        "Miqra according to the Masorah",
        "Miqra",
        Hebrew,
        "CC BY-SA",
        "Miqra according to the Masorah"
    ),
    sefaria!(
        "tanach-taamei",
        "Tanach with vowels and cantillation",
        "Tanach",
        Hebrew,
        "Public domain",
        "Tanach with Ta'amei Hamikra"
    ),
    sefaria!(
        "tanach-nikkud",
        "Tanach with vowels",
        "Tanach, vowels",
        Hebrew,
        "Public domain",
        "Tanach with Nikkud"
    ),
    sefaria!(
        "tanach-text",
        "Tanach, letters only",
        "Tanach, letters",
        Hebrew,
        "Public domain",
        "Tanach with Text Only"
    ),
    sefaria!(
        "jps1917",
        "JPS 1917",
        "JPS 1917",
        English,
        "Public domain",
        "The Holy Scriptures: A New Translation (JPS 1917)"
    ),
    sefaria!(
        "jps1985",
        "JPS 1985",
        "JPS 1985",
        English,
        "CC BY-NC",
        "Tanakh: The Holy Scriptures, published by JPS"
    ),
    sefaria!(
        "jps-gender-sensitive",
        "JPS, gender-sensitive edition",
        "JPS gender-sensitive",
        English,
        "CC BY-NC",
        "THE JPS TANAKH: Gender-Sensitive Edition"
    ),
    sefaria!(
        "koren",
        "Koren Jerusalem Bible",
        "Koren",
        English,
        "CC BY-NC",
        "The Koren Jerusalem Bible"
    ),
    free_use_bible!(
        "brenton-greek",
        "Septuagint (Brenton, Greek)",
        "Septuagint",
        Greek,
        "Public domain",
        "grc_bre",
        Brenton,
        &[]
    ),
    free_use_bible!(
        "brenton-english",
        "Septuagint (Brenton, English)",
        "Brenton",
        English,
        "Public domain",
        "eng_bre",
        Brenton,
        &[]
    ),
    SBLGNT,
    free_use_bible!(
        "byzantine",
        "Byzantine Greek New Testament",
        "Byzantine",
        Greek,
        "Public domain",
        "grc_byz",
        KingJames,
        &[(John, 1), (Corinthians2, 13), (John3, 1), (Revelation, 15)]
    ),
    free_use_bible!(
        "kjv",
        "King James Version with Apocrypha",
        "KJV",
        English,
        "Public domain",
        "eng_kja",
        KingJames,
        &[]
    ),
    free_use_bible!(
        "web",
        "World English Bible",
        "WEB",
        English,
        "Public domain",
        "ENGWEBP",
        KingJames,
        &[]
    ),
    free_use_bible!(
        "bsb",
        "Berean Standard Bible",
        "BSB",
        English,
        "Public domain",
        "BSB",
        KingJames,
        &[]
    ),
];

/// Sefaria's title for each book and its number of chapters.
const SEFARIA_BOOKS: &[(Book, &str, u16)] = &[
    (Genesis, "Genesis", 50),
    (Exodus, "Exodus", 40),
    (Leviticus, "Leviticus", 27),
    (Numbers, "Numbers", 36),
    (Deuteronomy, "Deuteronomy", 34),
    (Joshua, "Joshua", 24),
    (Judges, "Judges", 21),
    (Samuel1, "I Samuel", 31),
    (Samuel2, "II Samuel", 24),
    (Kings1, "I Kings", 22),
    (Kings2, "II Kings", 25),
    (Isaiah, "Isaiah", 66),
    (Jeremiah, "Jeremiah", 52),
    (Ezekiel, "Ezekiel", 48),
    (Hosea, "Hosea", 14),
    (Joel, "Joel", 4),
    (Amos, "Amos", 9),
    (Obadiah, "Obadiah", 1),
    (Jonah, "Jonah", 4),
    (Micah, "Micah", 7),
    (Nahum, "Nahum", 3),
    (Habakkuk, "Habakkuk", 3),
    (Zephaniah, "Zephaniah", 3),
    (Haggai, "Haggai", 2),
    (Zechariah, "Zechariah", 14),
    (Malachi, "Malachi", 3),
    (Psalms, "Psalms", 150),
    (Proverbs, "Proverbs", 31),
    (Job, "Job", 42),
    (SongOfSongs, "Song of Songs", 8),
    (Ruth, "Ruth", 4),
    (Lamentations, "Lamentations", 5),
    (Ecclesiastes, "Ecclesiastes", 12),
    (Esther, "Esther", 10),
    (Daniel, "Daniel", 12),
    (Ezra, "Ezra", 10),
    (Nehemiah, "Nehemiah", 13),
    (Chronicles1, "I Chronicles", 29),
    (Chronicles2, "II Chronicles", 36),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrangement::Arrangement;
    use crate::book::Book::{GreekEsther, Matthew};
    use std::collections::HashSet;

    fn edition(id: &str) -> &'static Edition {
        Edition::by_id(id).unwrap()
    }

    fn number(number: u16, text: &str) -> Verse {
        Verse {
            label: Label::Number(number, None),
            text: text.to_owned(),
        }
    }

    #[test]
    fn edition_ids_are_unique() {
        let ids: HashSet<_> = EDITIONS.iter().map(|edition| edition.id).collect();
        assert_eq!(ids.len(), EDITIONS.len());
    }

    #[test]
    fn sefaria_has_the_whole_tanakh() {
        let Request::Ready(contents) = edition("miqra").contents() else {
            panic!("the contents are known");
        };
        for entry in Arrangement::Tanakh.entries() {
            assert!(contents.chapters(entry.books[0]).is_some());
        }
        assert_eq!(contents.0.len(), 39);
        assert_eq!(contents.chapters(Joel), Some(1..=4));
        assert_eq!(contents.chapters(Matthew), None);
    }

    #[test]
    fn addresses_are_encoded() {
        assert_eq!(
            edition("jps1917").chapter(Samuel1, 3).unwrap(),
            Request::Fetch(
                "https://www.sefaria.org/api/v3/texts/I%20Samuel.3?version=english%7C\
                 The%20Holy%20Scriptures%3A%20A%20New%20Translation%20%28JPS%201917%29"
                    .to_owned()
            )
        );
        assert!(edition("jps1917").chapter(Matthew, 1).is_err());
        assert_eq!(
            edition("kjv").chapter(Matthew, 5).unwrap(),
            Request::Fetch("https://bible.helloao.org/api/eng_kja/MAT/5.json".to_owned())
        );
    }

    #[test]
    fn included_texts_need_no_request() {
        let sblgnt = edition("sblgnt");
        let Request::Ready(contents) = sblgnt.contents() else {
            panic!("the contents are included");
        };
        assert_eq!(contents.0.len(), 27);
        assert_eq!(contents.chapters(Matthew), Some(1..=28));
        let Ok(Request::Ready(verses)) = sblgnt.chapter(John, 1) else {
            panic!("the text is included");
        };
        assert_eq!(verses.len(), 51);
        assert_eq!(verses[1], number(2, "οὗτος ἦν ἐν ἀρχῇ πρὸς τὸν θεόν."));
        assert!(sblgnt.chapter(John, 22).is_err());
        assert!(sblgnt.chapter(Genesis, 1).is_err());
    }

    #[test]
    fn chapters_with_their_own_division_are_kept_apart() {
        let byzantine = edition("byzantine");
        let kjv = edition("kjv");
        assert_eq!(byzantine.numbering(John, 2), kjv.numbering(John, 2));
        assert_ne!(byzantine.numbering(John, 1), kjv.numbering(John, 1));
        assert_ne!(
            byzantine.numbering(Corinthians2, 13),
            edition("sblgnt").numbering(Corinthians2, 13)
        );
    }

    #[test]
    fn sefaria_chapters_keep_their_numbers_around_a_missing_verse() {
        let json = r#"{"versions": [
            {"versionTitle": "Another", "text": ["no"]},
            {"versionTitle": "The Koren Jerusalem Bible", "text": ["One", "", "Three"]}
        ]}"#;
        assert_eq!(
            edition("koren").parse_chapter(Genesis, json).unwrap(),
            [number(1, "One"), number(3, "Three")]
        );
    }

    #[test]
    fn missing_or_malformed_responses_are_errors() {
        let koren = edition("koren");
        let parse = |json| koren.parse_chapter(Genesis, json);
        assert!(matches!(
            parse(r#"{"versions": []}"#),
            Err(ResponseError::NoText)
        ));
        assert!(matches!(
            parse(r#"{"versions": [{"versionTitle": "The Koren Jerusalem Bible", "text": [""]}]}"#),
            Err(ResponseError::NoText)
        ));
        assert!(matches!(
            parse(r#"{"error": "no"}"#),
            Err(ResponseError::Json(_))
        ));
        assert!(matches!(parse("<html>"), Err(ResponseError::Json(_))));
        assert!(matches!(
            edition("kjv")
                .parse_chapter(Genesis, r#"{"chapter": {"content": [{"type": "verse"}]}}"#),
            Err(ResponseError::Unexpected(_))
        ));
    }

    #[test]
    fn footnotes_are_removed_with_everything_inside_them() {
        assert_eq!(
            plain_text(
                "When God began<sup class=\"footnote-marker\">a</sup><i class=\"footnote\"><b>When \
                 </b>Others “<i>In the beginning</i>.”</i> to create<br>the <i>heaven</i>"
            ),
            "When God began to create\nthe heaven"
        );
        assert_eq!(
            plain_text("in alarm.<sup>d</sup> with blubber.<sup>-a</sup> It"),
            "in alarm. with blubber. It"
        );
    }

    #[test]
    fn hebrew_markup_is_reduced_to_its_text() {
        // A raised letter in Psalm 80:14 is part of the word, unlike a note mark.
        assert_eq!(plain_text("מִיָּ֑<sup>עַ</sup>ר"), "מִיָּ֑עַר");
        assert_eq!(
            plain_text("אֲשֶׁ֣ר&thinsp;<b>׀</b> לֹא&nbsp;<span class=\"mam-spi-pe\">{פ}</span><br>"),
            "אֲשֶׁ֣ר\u{2009}׀ לֹא {פ}"
        );
    }

    #[test]
    fn stray_markup_characters_do_not_lose_text() {
        assert_eq!(
            plain_text("a & b &amp; c &unknown; d"),
            "a & b & c &unknown; d"
        );
        assert_eq!(plain_text("&#1488;&#x5d1;&#xD800;"), "אב&#xD800;");
        assert_eq!(plain_text("a < b"), "a < b");
        assert_eq!(plain_text("&"), "&");
        assert_eq!(plain_text(""), "");
    }

    #[test]
    fn free_use_bible_chapters_keep_titles_and_poetry() {
        let json = r#"{"chapter": {"number": 51, "content": [
            {"type": "heading", "content": ["Create in Me"]},
            {"type": "hebrew_subtitle", "content": ["A Psalm of David."]},
            {"type": "verse", "number": 1, "content": [
                {"text": "Have mercy,", "poem": 1}, {"noteId": 2}, {"text": "blot out.", "poem": 2},
                {"lineBreak": true}]},
            {"type": "line_break"},
            {"type": "verse", "number": 1, "content": [
                "He said", {"noteId": 3}, ", ", {"text": "Follow me", "wordsOfJesus": true}, "."]}
        ]}}"#;
        assert_eq!(
            edition("kjv").parse_chapter(Psalms, json).unwrap(),
            [
                Verse {
                    label: Label::Title,
                    text: "A Psalm of David.".to_owned()
                },
                number(1, "Have mercy,\nblot out."),
                number(1, "He said, Follow me."),
            ]
        );
    }

    #[test]
    fn a_title_inside_verse_1_is_taken_out_of_it() {
        let json = r#"{"chapter": {"content": [
            {"type": "hebrew_subtitle", "content": ["Psalms 42–72"]},
            {"type": "verse", "number": 1, "content": [
                {"text": "A Maskil", "descriptive": true}, {"noteId": 1},
                {"text": "of David.", "descriptive": true}, {"lineBreak": true},
                {"text": "The fool says", "poem": 1}]},
            {"type": "verse", "number": 2, "content": [
                "¶ I will observe.", {"text": "BETH", "descriptive": true}]}
        ]}}"#;
        assert_eq!(
            edition("bsb").parse_chapter(Psalms, json).unwrap(),
            [
                Verse {
                    label: Label::Title,
                    text: "A Maskil of David.".to_owned()
                },
                number(1, "The fool says"),
                number(2, "I will observe."),
            ]
        );
        // Brenton numbers the titles, so they stay in their verse.
        assert_eq!(
            edition("brenton-english")
                .parse_chapter(Psalms, json)
                .unwrap()[0],
            number(1, "A Maskil of David.\nThe fool says")
        );
    }

    #[test]
    fn contents_skip_unknown_books() {
        let json = r#"{"books": [
            {"id": "ESG", "firstChapterNumber": 10, "lastChapterNumber": 16},
            {"id": "XXA", "firstChapterNumber": 1, "lastChapterNumber": 1}
        ]}"#;
        let contents = Contents::parse(json).unwrap();
        assert_eq!(contents.0.len(), 1);
        assert_eq!(contents.chapters(GreekEsther), Some(10..=16));
    }
}
