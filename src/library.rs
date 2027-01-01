//! The editions that can be read, and where their texts come from.
//!
//! An edition is described by an `edition.toml`, see `docs/editions.md`. This
//! module reads descriptions, builds addresses and reads responses. It doesn't use
//! the network or files, so that it also works where those are reached
//! differently, as in a browser.

use crate::book::Book::{
    self, AdditionsToEsther, Amos, Baruch, Bel, Chronicles1, Chronicles2, Daniel, Deuteronomy,
    Ecclesiastes, Esther, Exodus, Ezekiel, Ezra, Genesis, GreekDaniel, GreekEsther, Habakkuk,
    Haggai, Hosea, Isaiah, Jeremiah, Job, Joel, Jonah, Joshua, Judges, Kings1, Kings2,
    Lamentations, LetterOfJeremiah, Leviticus, Malachi, Micah, Nahum, Nehemiah, Numbers, Obadiah,
    Proverbs, Psalm151, Psalms, Ruth, Samuel1, Samuel2, SongOfSongs, Susanna, Zechariah, Zephaniah,
};
use crate::reference::{Label, Locator, MAX_NUMBER, Reference};
use crate::text::{self, TextError};
use serde::{Deserialize, Deserializer, de};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::{self, Write};
use std::path::{Path, PathBuf};

/// Where an edition's texts come from.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "service",
    rename_all = "kebab-case",
    rename_all_fields = "kebab-case",
    deny_unknown_fields
)]
pub enum Source {
    /// Text files in the edition's folder. This is what an `edition.toml` without
    /// a source means.
    #[serde(skip)]
    Files,
    /// <https://www.sefaria.org>
    Sefaria {
        /// Sefaria's `versionTitle`.
        version: String,
        /// Sefaria's `languageFamilyName`, such as `hebrew`.
        language: String,
    },
    /// <https://bible.helloao.org>
    FreeUseBible {
        id: String,
        /// The service puts the titles of psalms at the start of verse 1, though
        /// the edition doesn't count them as part of it.
        #[serde(default)]
        separate_psalm_titles: bool,
    },
}

impl Source {
    /// The service's name, or `None` for files.
    #[must_use]
    pub fn service(&self) -> Option<&'static str> {
        match self {
            Source::Files => None,
            Source::Sefaria { .. } => Some("Sefaria"),
            Source::FreeUseBible { .. } => Some("Free Use Bible API"),
        }
    }
}

/// Chapters with the same numbering have verse numbers that mean the same.
///
/// A versification file says how a numbering relates to others. Without one,
/// editions are lined up only with others of the same numbering.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Numbering {
    Shared(String),
    /// Used by one edition only, given by its id.
    Own(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edition {
    /// The name of the edition's folder. Saved settings refer to it.
    pub id: String,
    pub folder: PathBuf,
    pub name: String,
    pub short_name: String,
    /// A language tag, such as `en` or `grc`.
    pub language: String,
    pub licence: String,
    pub source: Source,
    numbering: Option<String>,
    own_chapters: Vec<(Book, Label)>,
}

impl Edition {
    /// Reads the `edition.toml` of the edition in `folder`.
    ///
    /// # Errors
    /// Returns an error if the TOML is invalid, or has missing, unknown or wrong values.
    pub fn parse(id: &str, folder: &Path, toml: &str) -> Result<Self, toml::de::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "kebab-case", deny_unknown_fields)]
        struct Description {
            name: String,
            short_name: Option<String>,
            language: String,
            licence: String,
            numbering: Option<String>,
            #[serde(default)]
            own_chapters: Vec<ChapterName>,
            source: Option<Source>,
        }
        struct ChapterName(Book, Label);
        impl<'de> Deserialize<'de> for ChapterName {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let name = String::deserialize(deserializer)?;
                let Reference { book, locator } = name.parse().map_err(de::Error::custom)?;
                match (locator.labels(), locator.part()) {
                    ([chapter], None) => Ok(Self(book, *chapter)),
                    _ => Err(de::Error::custom(format!("{name:?} is not a chapter"))),
                }
            }
        }
        let description: Description = toml::from_str(toml)?;
        Ok(Self {
            id: id.to_owned(),
            folder: folder.to_owned(),
            short_name: description
                .short_name
                .unwrap_or_else(|| description.name.clone()),
            name: description.name,
            language: description.language,
            licence: description.licence,
            source: description.source.unwrap_or(Source::Files),
            numbering: description.numbering,
            own_chapters: description
                .own_chapters
                .into_iter()
                .map(|ChapterName(book, chapter)| (book, chapter))
                .collect(),
        })
    }

    #[must_use]
    pub fn right_to_left(&self) -> bool {
        let language = self.language.split('-').next().unwrap_or_default();
        [
            "ar", "arc", "fa", "hbo", "he", "sam", "syc", "syr", "ur", "yi",
        ]
        .contains(&language)
    }

    /// The numbering in all chapters but those the edition divides differently.
    #[must_use]
    pub fn main_numbering(&self) -> Numbering {
        match &self.numbering {
            Some(name) => Numbering::Shared(name.clone()),
            None => Numbering::Own(self.id.clone()),
        }
    }

    #[must_use]
    pub fn numbering(&self, book: Book, chapter: Label) -> Numbering {
        if self.own_chapters.contains(&(book, chapter)) {
            Numbering::Own(self.id.clone())
        } else {
            self.main_numbering()
        }
    }

    #[must_use]
    pub fn contents(&self) -> Request<Contents> {
        match &self.source {
            Source::Files => Request::Fetch(Location::Texts(self.folder.clone())),
            Source::Sefaria { .. } => Request::Ready(Contents::new(
                SEFARIA_BOOKS
                    .iter()
                    .map(|&(book, _, chapters)| (book, numbers(1, chapters)))
                    .collect(),
            )),
            Source::FreeUseBible { id, .. } => Request::Fetch(Location::Url(format!(
                "{FREE_USE_BIBLE}/{}/books.json",
                encode(id)
            ))),
        }
    }

    /// Reads what [`Edition::contents`] asked for. Books the program doesn't know
    /// are left out of a service's list, but are errors in files.
    ///
    /// # Errors
    /// Returns an error if a document is invalid or there are no texts.
    pub fn parse_contents(&self, documents: &[Document]) -> Result<Contents, ResponseError> {
        match self.source {
            Source::Files => contents_of_files(documents),
            Source::Sefaria { .. } => Err(ResponseError::Unexpected("nothing was asked for")),
            Source::FreeUseBible { .. } => contents_of_free_use_bible(only(documents)?),
        }
    }

    /// Asks for a chapter, as named by [`Contents::stored`].
    ///
    /// # Errors
    /// Returns an error if the service is known not to have the book.
    pub fn chapter(&self, book: Book, chapter: Label) -> Result<Location, ResponseError> {
        match &self.source {
            Source::Files => Ok(Location::File(
                self.folder.join(format!("{}.txt", book.code())),
            )),
            Source::Sefaria { version, language } => {
                let (_, title, _) = SEFARIA_BOOKS
                    .iter()
                    .find(|(found, ..)| *found == book)
                    .ok_or(ResponseError::NoText)?;
                Ok(Location::Url(format!(
                    "https://www.sefaria.org/api/v3/texts/{}.{chapter}?version={}",
                    encode(title),
                    encode(&format!("{language}|{version}")),
                )))
            }
            Source::FreeUseBible { id, .. } => Ok(Location::Url(format!(
                "{FREE_USE_BIBLE}/{}/{}/{chapter}.json",
                encode(id),
                book.code()
            ))),
        }
    }

    /// Reads what [`Edition::chapter`] asked for.
    ///
    /// # Errors
    /// Returns an error if the document is invalid or lacks the chapter.
    pub fn parse_chapter(
        &self,
        book: Book,
        chapter: Label,
        documents: &[Document],
    ) -> Result<Vec<Verse>, ResponseError> {
        let document = only(documents)?;
        let verses = match &self.source {
            Source::Files => verses_of_file(document)?
                .into_iter()
                .filter(|(found, _)| *found == chapter)
                .map(|(_, verse)| verse)
                .collect(),
            Source::Sefaria { version, .. } => parse_sefaria(&document.text, version)?,
            Source::FreeUseBible {
                separate_psalm_titles,
                ..
            } => parse_free_use_bible(&document.text, *separate_psalm_titles && book == Psalms)?,
        };
        if verses.is_empty() {
            return Err(ResponseError::NoText);
        }
        Ok(verses)
    }
}

/// What an edition needs in order to give its contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request<T> {
    Ready(T),
    Fetch(Location),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// The response is JSON.
    Url(String),
    File(PathBuf),
    /// Every `.txt` file directly in this folder.
    Texts(PathBuf),
}

/// A file or response that was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// The file's name or the address.
    pub name: String,
    pub text: String,
}

fn only(documents: &[Document]) -> Result<&Document, ResponseError> {
    match documents {
        [document] => Ok(document),
        _ => Err(ResponseError::Unexpected("expected one document")),
    }
}

/// Which books an edition has, and their chapters in order.
///
/// These are the program's books, not the edition's: what an edition joins is listed
/// apart, so that only the arrangement decides what is shown as one book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contents {
    books: HashMap<Book, Vec<Label>>,
    /// Where the edition itself has the chapters that are listed elsewhere.
    moved: HashMap<(Book, Label), (Book, Label)>,
}

/// Chapters that some editions count as part of another book: the edition's book, its
/// first and last chapter there, and the book they are, whose chapters begin with 1.
const SEPARATED: &[(Book, u16, u16, Book)] = &[
    (Psalms, 151, 151, Psalm151),
    (Baruch, 6, 6, LetterOfJeremiah),
    (Daniel, 13, 13, Susanna),
    (Daniel, 14, 14, Bel),
    (GreekDaniel, 13, 13, Susanna),
    (GreekDaniel, 14, 14, Bel),
    // The Greek Second Esdras is Ezra and Nehemiah together.
    (Ezra, 11, 23, Nehemiah),
];

impl Contents {
    /// Never empty.
    #[must_use]
    pub fn chapters(&self, book: Book) -> Option<&[Label]> {
        self.books.get(&book).map(Vec::as_slice)
    }

    /// The book and chapter to ask the edition for.
    #[must_use]
    pub fn stored(&self, book: Book, chapter: Label) -> (Book, Label) {
        self.moved
            .get(&(book, chapter))
            .copied()
            .unwrap_or((book, chapter))
    }

    fn new(mut books: HashMap<Book, Vec<Label>>) -> Self {
        let mut moved = HashMap::new();
        for &(whole, first, last, part) in SEPARATED {
            // An edition with the book itself means something else by the chapter.
            if books.contains_key(&part) {
                continue;
            }
            let Some(chapters) = books.get_mut(&whole) else {
                continue;
            };
            let found: Vec<_> = numbers(first, last)
                .into_iter()
                .zip(numbers(1, last - first + 1))
                .filter(|(stored, _)| chapters.contains(stored))
                .collect();
            if found.is_empty() {
                continue;
            }
            chapters.retain(|chapter| !found.iter().any(|(stored, _)| stored == chapter));
            if chapters.is_empty() {
                books.remove(&whole);
            }
            books.insert(part, found.iter().map(|(_, chapter)| *chapter).collect());
            moved.extend(
                found
                    .into_iter()
                    .map(|(stored, chapter)| ((part, chapter), (whole, stored))),
            );
        }
        // Without a first chapter it isn't the whole Greek book, only the additions
        // gathered at the end, as in the King James Version.
        if !books.contains_key(&AdditionsToEsther)
            && let Some(chapters) = books.get(&GreekEsther)
            && !chapters.contains(&Label::Number(1, None))
            && let Some(chapters) = books.remove(&GreekEsther)
        {
            moved.extend(
                chapters
                    .iter()
                    .map(|chapter| ((AdditionsToEsther, *chapter), (GreekEsther, *chapter))),
            );
            books.insert(AdditionsToEsther, chapters);
        }
        Self { books, moved }
    }
}

fn numbers(first: u16, last: u16) -> Vec<Label> {
    (first..=last)
        .map(|number| Label::Number(number, None))
        .collect()
}

fn contents_of_files(documents: &[Document]) -> Result<Contents, ResponseError> {
    let mut books = HashMap::new();
    for document in documents {
        let code = document.name.trim_end_matches(".txt");
        let book = code
            .parse()
            .map_err(|_| ResponseError::File(document.name.clone(), FileError::Name))?;
        let mut chapters = Vec::new();
        for (chapter, _) in verses_of_file(document)? {
            if !chapters.contains(&chapter) {
                chapters.push(chapter);
            }
        }
        books.insert(book, chapters);
    }
    if books.is_empty() {
        return Err(ResponseError::NoText);
    }
    Ok(Contents::new(books))
}

/// The verses of a file that holds one book, each with its chapter.
fn verses_of_file(document: &Document) -> Result<Vec<(Label, Verse)>, ResponseError> {
    let fail = |error| ResponseError::File(document.name.clone(), error);
    let mut books = text::parse(&document.text).map_err(|error| fail(FileError::Text(error)))?;
    let (Some(found), true) = (books.pop(), books.is_empty()) else {
        return Err(fail(FileError::NotOneBook));
    };
    if document.name != format!("{}.txt", found.book.code()) {
        return Err(fail(FileError::Name));
    }
    found
        .verses
        .into_iter()
        .map(
            |verse| match (verse.locator.labels(), verse.locator.part()) {
                (&[chapter, label], None) => Ok((
                    chapter,
                    Verse {
                        label,
                        text: verse.text,
                    },
                )),
                _ => Err(fail(FileError::Locator(verse.locator))),
            },
        )
        .collect()
}

fn contents_of_free_use_bible(document: &Document) -> Result<Contents, ResponseError> {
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
    let response: Response = serde_json::from_str(&document.text)?;
    Ok(Contents::new(
        response
            .books
            .into_iter()
            .filter(|entry| {
                (1..=entry.last_chapter_number).contains(&entry.first_chapter_number)
                    && entry.last_chapter_number <= MAX_NUMBER
            })
            .filter_map(|entry| {
                let book = entry.id.parse().ok()?;
                let chapters = numbers(entry.first_chapter_number, entry.last_chapter_number);
                Some((book, chapters))
            })
            .collect(),
    ))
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
    /// The response is valid but not what the service documents.
    Unexpected(&'static str),
    NoText,
    /// A file, by name, and what is wrong with it.
    File(String, FileError),
}

#[derive(Debug)]
pub enum FileError {
    Text(TextError),
    NotOneBook,
    /// The name isn't the code of the book inside.
    Name,
    /// Not a chapter and a verse.
    Locator(Locator),
}

impl fmt::Display for ResponseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResponseError::Json(error) => write!(f, "the response could not be read: {error}"),
            ResponseError::Unexpected(what) => {
                write!(f, "the response could not be read: {what}")
            }
            ResponseError::NoText => f.write_str("there is no text"),
            ResponseError::File(name, error) => match error {
                FileError::Text(error) => write!(f, "{name}: {error}"),
                FileError::NotOneBook => write!(f, "{name}: a file must hold one book"),
                FileError::Name => {
                    write!(f, "{name}: a file must be named after its book, as GEN.txt")
                }
                FileError::Locator(locator) => {
                    write!(f, "{name}: {locator} is not a chapter and a verse")
                }
            },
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
    use crate::book::Book::{John, Matthew};

    fn edition(toml: &str) -> Edition {
        let head = "name = 'Test'\nlanguage = 'en'\nlicence = 'none'\n";
        Edition::parse("test", Path::new("test"), &format!("{head}{toml}")).unwrap()
    }

    fn sefaria(version: &str) -> Edition {
        edition(&format!(
            "[source]\nservice = 'sefaria'\nlanguage = 'english'\nversion = '{version}'"
        ))
    }

    fn free_use_bible(rest: &str) -> Edition {
        edition(&format!(
            "[source]\nservice = 'free-use-bible'\nid = 'eng_kja'\n{rest}"
        ))
    }

    fn document(name: &str, text: &str) -> Document {
        Document {
            name: name.to_owned(),
            text: text.to_owned(),
        }
    }

    fn chapter(number: u16) -> Label {
        Label::Number(number, None)
    }

    /// Reads a response for a chapter whose number doesn't matter.
    fn parse(edition: &Edition, book: Book, json: &str) -> Result<Vec<Verse>, ResponseError> {
        edition.parse_chapter(book, chapter(1), &[document("", json)])
    }

    fn number(number: u16, text: &str) -> Verse {
        Verse {
            label: Label::Number(number, None),
            text: text.to_owned(),
        }
    }

    #[test]
    fn sefaria_chapters_keep_their_numbers_around_a_missing_verse() {
        let json = r#"{"versions": [
            {"versionTitle": "Another", "text": ["no"]},
            {"versionTitle": "The Koren Jerusalem Bible", "text": ["One", "", "Three"]}
        ]}"#;
        assert_eq!(
            parse(&sefaria("The Koren Jerusalem Bible"), Genesis, json).unwrap(),
            [number(1, "One"), number(3, "Three")]
        );
    }

    #[test]
    fn missing_or_malformed_responses_are_errors() {
        let koren = sefaria("The Koren Jerusalem Bible");
        let parse_koren = |json| parse(&koren, Genesis, json);
        assert!(matches!(
            parse_koren(r#"{"versions": []}"#),
            Err(ResponseError::NoText)
        ));
        assert!(matches!(
            parse_koren(
                r#"{"versions": [{"versionTitle": "The Koren Jerusalem Bible", "text": [""]}]}"#
            ),
            Err(ResponseError::NoText)
        ));
        assert!(matches!(
            parse_koren(r#"{"error": "no"}"#),
            Err(ResponseError::Json(_))
        ));
        assert!(matches!(parse_koren("<html>"), Err(ResponseError::Json(_))));
        assert!(matches!(
            parse(
                &free_use_bible(""),
                Genesis,
                r#"{"chapter": {"content": [{"type": "verse"}]}}"#
            ),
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
            parse(&free_use_bible(""), Psalms, json).unwrap(),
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
            parse(
                &free_use_bible("separate-psalm-titles = true"),
                Psalms,
                json
            )
            .unwrap(),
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
            parse(&free_use_bible(""), Psalms, json).unwrap()[0],
            number(1, "A Maskil of David.\nThe fool says")
        );
    }

    #[test]
    fn contents_skip_unknown_books() {
        let json = r#"{"books": [
            {"id": "ESG", "firstChapterNumber": 10, "lastChapterNumber": 16},
            {"id": "XXA", "firstChapterNumber": 1, "lastChapterNumber": 1}
        ]}"#;
        let contents = free_use_bible("")
            .parse_contents(&[document("", json)])
            .unwrap();
        assert_eq!(contents.books.len(), 1);
        assert_eq!(
            contents.chapters(AdditionsToEsther),
            Some(numbers(10, 16).as_slice())
        );
    }

    #[test]
    fn mistakes_in_descriptions_are_reported() {
        let parse = |toml: &str| Edition::parse("test", Path::new("test"), toml);
        let head = "name = 'Test'\nlanguage = 'en'\nlicence = 'none'\n";
        assert!(parse(head).is_ok());
        for wrong in [
            "licenses = 'x'",
            "own-chapters = ['GEN 1:2']",
            "own-chapters = ['Genesis 1']",
            "[source]\nservice = 'unknown'",
            "[source]\nservice = 'sefaria'\nversion = 'x'",
            "[source]\nservice = 'free-use-bible'\nid = 'x'\nlanguage = 'y'",
        ] {
            assert!(parse(&format!("{head}{wrong}")).is_err(), "{wrong}");
        }
        assert!(parse("name = 'Test'").is_err());
    }

    #[test]
    fn hebrew_script_runs_right_to_left() {
        let with = |language: &str| {
            let toml = format!("name = 'x'\nlicence = 'x'\nlanguage = '{language}'");
            Edition::parse("x", Path::new("x"), &toml).unwrap()
        };
        assert!(with("hbo").right_to_left());
        assert!(with("he-IL").right_to_left());
        assert!(!with("grc").right_to_left());
    }

    #[test]
    fn own_chapters_and_unnamed_numberings_match_nothing_else() {
        let edition = edition("numbering = 'n'\nown-chapters = ['JHN 1']");
        let shared = Numbering::Shared("n".to_owned());
        let own = Numbering::Own("test".to_owned());
        assert_eq!(edition.numbering(John, chapter(2)), shared);
        assert_eq!(edition.numbering(John, chapter(1)), own);
        assert_eq!(self::edition("").numbering(John, chapter(2)), own);
    }

    #[test]
    fn addresses_are_encoded() {
        let url = |edition: Edition, book, number| edition.chapter(book, chapter(number));
        assert_eq!(
            url(sefaria("A: B (1)"), Samuel1, 3).unwrap(),
            Location::Url(
                "https://www.sefaria.org/api/v3/texts/I%20Samuel.3\
                 ?version=english%7CA%3A%20B%20%281%29"
                    .to_owned()
            )
        );
        assert!(url(sefaria("x"), Matthew, 1).is_err());
        assert_eq!(
            url(free_use_bible(""), Matthew, 5).unwrap(),
            Location::Url("https://bible.helloao.org/api/eng_kja/MAT/5.json".to_owned())
        );
    }

    #[test]
    fn files_give_chapters_in_their_own_order() {
        let edition = edition("");
        let file = document(
            "ESG.txt",
            "ESG A:1\tfirst\nESG 1:1\tsecond\nESG 1:1a\tthird\nESG A:2\tlast\n",
        );
        let contents = edition.parse_contents(std::slice::from_ref(&file)).unwrap();
        assert_eq!(
            contents.chapters(GreekEsther),
            Some([Label::Letter('A'), chapter(1)].as_slice())
        );
        let verses = edition
            .parse_chapter(GreekEsther, Label::Letter('A'), &[file])
            .unwrap();
        assert_eq!(verses, [number(1, "first"), number(2, "last")]);
    }

    /// The contents of an edition with these chapters.
    fn stored_as(books: &[(Book, u16, u16)]) -> Contents {
        let chapters = |&(book, first, last)| (book, numbers(first, last));
        Contents::new(books.iter().map(chapters).collect())
    }

    #[test]
    fn joined_books_are_listed_apart() {
        for (stored, listed, from) in [
            (vec![(Psalms, 1, 151)], (Psalm151, 1), (Psalms, 151)),
            (vec![(Baruch, 1, 6)], (LetterOfJeremiah, 1), (Baruch, 6)),
            (vec![(Daniel, 1, 14)], (Susanna, 1), (Daniel, 13)),
            (vec![(GreekDaniel, 1, 14)], (Bel, 1), (GreekDaniel, 14)),
            (vec![(Ezra, 1, 23)], (Nehemiah, 13), (Ezra, 23)),
            (
                vec![(GreekEsther, 10, 16)],
                (AdditionsToEsther, 11),
                (GreekEsther, 11),
            ),
            // Already apart
            (
                vec![(Psalms, 1, 150), (Psalm151, 1, 1)],
                (Psalm151, 1),
                (Psalm151, 1),
            ),
        ] {
            let contents = stored_as(&stored);
            let (book, number) = listed;
            assert!(
                contents
                    .chapters(book)
                    .is_some_and(|chapters| chapters.contains(&chapter(number))),
                "{listed:?}"
            );
            assert_eq!(
                contents.stored(book, chapter(number)),
                (from.0, chapter(from.1))
            );
        }
        let contents = stored_as(&[(Daniel, 1, 14), (Ezra, 1, 23), (GreekEsther, 1, 10)]);
        assert_eq!(contents.chapters(Daniel), Some(numbers(1, 12).as_slice()));
        assert_eq!(contents.chapters(Ezra), Some(numbers(1, 10).as_slice()));
        assert_eq!(contents.chapters(AdditionsToEsther), None);
    }

    #[test]
    fn mistakes_in_files_name_the_file() {
        for (name, text, message) in [
            ("GEN.txt", "GEN 1:1 x", "GEN.txt: line 1: expected a tab"),
            ("GEN.txt", "EXO 1:1\tx", "GEN.txt: a file must be named"),
            ("notes.txt", "", "notes.txt: a file must be named"),
            ("GEN.txt", "", "GEN.txt: a file must hold one book"),
            ("GEN.txt", "GEN 1:1!a\tx", "GEN.txt: 1:1!a is not a chapter"),
            ("GEN.txt", "GEN 1\tx", "GEN.txt: 1 is not a chapter"),
        ] {
            let error = edition("")
                .parse_contents(&[document(name, text)])
                .unwrap_err()
                .to_string();
            assert!(error.starts_with(message), "{error}");
        }
    }
}
