//! Versification files, which say what each verse of an edition contains.
//!
//! Editions are never mapped to each other. Each one maps its verses to a shared
//! list of passages, and two verses match when they have a passage in common.
//! `docs/versification.md` describes the file formats.

use crate::book::Book;
use crate::library::{Edition, Numbering};
use crate::reference::{Label, Locator, ReferenceError};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// The smallest stretch of text that the program matches.
///
/// It is written like a reference, but it is only a name: it doesn't have to
/// agree with the numbering of any edition.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PassageId {
    pub list: Book,
    pub locator: Locator,
}

/// The passages of one book in all its versions, in a fixed order.
#[derive(Clone, Debug)]
pub struct PassageList {
    book: Book,
    passages: Vec<Locator>,
    known: HashSet<Locator>,
}

/// One edition's verses for one book, in the edition's own order.
#[derive(Clone, Debug)]
pub struct Versification {
    name: String,
    book: Book,
    /// The list whose passages must all be accounted for.
    home: Book,
    verses: Vec<Verse>,
    lacks: Vec<(usize, PassageId)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verse {
    pub locator: Locator,
    /// How many verses before it have the same number.
    pub nth: usize,
    /// Never empty.
    pub passages: Vec<PassageId>,
    line: usize,
}

/// Every passage list and versification that was found.
#[derive(Clone, Debug, Default)]
pub struct Versifications {
    lists: HashMap<Book, PassageList>,
    /// An edition's own file goes before that of its numbering.
    files: HashMap<(Numbering, Book), Versification>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Counted from 1.
    pub line: usize,
    pub kind: ParseErrorKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// A header line is missing or out of place. Holds its expected form.
    Header(&'static str),
    Statement,
    Reference(ReferenceError),
    Range(String),
    /// `=` needs as many passages as verses.
    Unequal {
        verses: usize,
        passages: usize,
    },
    /// `covers` and `repeats` take a single verse.
    SeveralVerses,
    RepeatedVerse(Locator),
    RepeatedPassage(PassageId),
}

/// Something wrong between a versification and the passage lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    MissingList(Book),
    UnknownPassage {
        line: usize,
        passage: PassageId,
    },
    /// The file neither covers the passage nor says that the edition lacks it.
    Unaccounted(PassageId),
}

impl PassageList {
    /// Reads a passage list.
    ///
    /// # Errors
    /// Returns an error for an invalid header, range, reference, or repeated passage.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut lines = Lines::new(text);
        let book = lines.header("passages", "passages BOOK", str::parse::<Book>)?;
        let mut list = Self {
            book,
            passages: Vec::new(),
            known: HashSet::new(),
        };
        for (line, statement) in lines {
            for locator in parse_ranges(statement).map_err(at(line))? {
                if !list.known.insert(locator.clone()) {
                    let passage = PassageId {
                        list: book,
                        locator,
                    };
                    return Err(at(line)(ParseErrorKind::RepeatedPassage(passage)));
                }
                list.passages.push(locator);
            }
        }
        Ok(list)
    }

    #[must_use]
    pub fn book(&self) -> Book {
        self.book
    }

    #[must_use]
    pub fn passages(&self) -> &[Locator] {
        &self.passages
    }

    #[must_use]
    pub fn contains(&self, locator: &Locator) -> bool {
        self.known.contains(locator)
    }
}

impl Versification {
    /// Reads an edition's versification.
    ///
    /// # Errors
    /// Returns an error for invalid headers or statements, mismatched ranges,
    /// or repeated verses or passages.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut lines = Lines::new(text);
        let name = lines.header("versification", "versification NAME", |name| {
            if name.is_empty() || name.contains(char::is_whitespace) {
                Err(())
            } else {
                Ok(name.to_owned())
            }
        })?;
        let book = lines.header("book", "book BOOK", str::parse::<Book>)?;
        let home = lines.header("passages", "passages BOOK", str::parse::<Book>)?;

        let mut result = Self {
            name,
            book,
            home,
            verses: Vec::new(),
            lacks: Vec::new(),
        };
        let mut seen_verses = HashSet::new();
        let mut seen_passages = HashSet::new();
        for (line, statement) in lines {
            let fail = at(line);
            let parsed = parse_statement(statement, home).map_err(&fail)?;
            let passages = match &parsed {
                Statement::Verses(verses) => verses.iter().flat_map(|verse| &verse.1).collect(),
                Statement::Repeats(_, groups) => groups.iter().flatten().collect(),
                Statement::Lacks(passages) => passages.iter().collect::<Vec<_>>(),
            };
            for passage in passages {
                if !seen_passages.insert(passage.clone()) {
                    return Err(fail(ParseErrorKind::RepeatedPassage(passage.clone())));
                }
            }
            match parsed {
                Statement::Lacks(passages) => {
                    result
                        .lacks
                        .extend(passages.into_iter().map(|passage| (line, passage)));
                }
                Statement::Verses(verses) => {
                    for (locator, passages) in verses {
                        if !seen_verses.insert(locator.clone()) {
                            return Err(fail(ParseErrorKind::RepeatedVerse(locator)));
                        }
                        result.verses.push(Verse {
                            locator,
                            nth: 0,
                            passages,
                            line,
                        });
                    }
                }
                Statement::Repeats(locator, groups) => {
                    if !seen_verses.insert(locator.clone()) {
                        return Err(fail(ParseErrorKind::RepeatedVerse(locator)));
                    }
                    let verses = groups.into_iter().enumerate();
                    result.verses.extend(verses.map(|(nth, passages)| Verse {
                        locator: locator.clone(),
                        nth,
                        passages,
                        line,
                    }));
                }
            }
        }
        Ok(result)
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn book(&self) -> Book {
        self.book
    }

    #[must_use]
    pub fn verses(&self) -> &[Verse] {
        &self.verses
    }

    /// The book whose passage list this uses. Editions can be lined up if it is the
    /// same.
    #[must_use]
    pub fn home(&self) -> Book {
        self.home
    }

    /// Passages the file states that the edition doesn't have.
    pub fn lacks(&self) -> impl Iterator<Item = &PassageId> {
        self.lacks.iter().map(|(_, passage)| passage)
    }

    /// The verses of another edition that go with a chapter of this one, wherever the
    /// other has them. A verse that this edition lacks goes with the verse before it.
    #[must_use]
    pub fn matching<'a>(&self, chapter: Label, other: &'a Self) -> Vec<&'a Verse> {
        // Whether each passage is in the chapter.
        let mut passages: HashMap<&PassageId, bool> = HashMap::new();
        for verse in &self.verses {
            let inside = verse.locator.labels()[0] == chapter;
            passages.extend(verse.passages.iter().map(|passage| (passage, inside)));
        }
        let places: Vec<Option<bool>> = other
            .verses
            .iter()
            .map(|verse| {
                let found = verse.passages.iter().filter_map(|id| passages.get(id));
                found.copied().reduce(|a, b| a || b)
            })
            .collect();
        let mut inside = places.iter().flatten().next().copied().unwrap_or(false);
        let mut found = Vec::new();
        for (verse, place) in other.verses.iter().zip(places) {
            inside = place.unwrap_or(inside);
            if inside {
                found.push(verse);
            }
        }
        found
    }

    /// A verse by its number and how many before it have the same one. Past the last
    /// that the file mentions, it is the last. `None` if the file has no such number.
    #[must_use]
    pub fn verse(&self, chapter: Label, label: Label, nth: usize) -> Option<&Verse> {
        self.verses
            .iter()
            .filter(|verse| verse.locator.labels() == [chapter, label])
            .take(nth + 1)
            .last()
    }

    /// Compares the file with the passage lists it refers to.
    ///
    /// Only the home list has to be covered completely. 1 Esdras uses passages of
    /// 2 Chronicles without having to account for that whole book.
    #[must_use]
    pub fn check(&self, lists: &HashMap<Book, PassageList>) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut missing = HashSet::new();
        let mut used = HashSet::new();
        let covered = self
            .verses
            .iter()
            .flat_map(|verse| verse.passages.iter().map(|passage| (verse.line, passage)));
        let lacking = self.lacks.iter().map(|(line, passage)| (*line, passage));
        for (line, passage) in covered.chain(lacking) {
            used.insert(passage);
            match lists.get(&passage.list) {
                None => {
                    if missing.insert(passage.list) {
                        problems.push(Problem::MissingList(passage.list));
                    }
                }
                Some(list) if !list.contains(&passage.locator) => {
                    problems.push(Problem::UnknownPassage {
                        line,
                        passage: passage.clone(),
                    });
                }
                Some(_) => {}
            }
        }
        match lists.get(&self.home) {
            None if missing.contains(&self.home) => {}
            None => problems.push(Problem::MissingList(self.home)),
            Some(home) => {
                for locator in home.passages() {
                    let passage = PassageId {
                        list: self.home,
                        locator: locator.clone(),
                    };
                    if !used.contains(&passage) {
                        problems.push(Problem::Unaccounted(passage));
                    }
                }
            }
        }
        problems
    }
}

impl Versifications {
    /// Adds a passage list, in place of any other for the same book.
    pub fn add_list(&mut self, list: PassageList) {
        self.lists.insert(list.book(), list);
    }

    /// Adds the versification of a numbering or a single edition, in place of any
    /// other that it has for the same book. The passage lists must be there already.
    ///
    /// # Errors
    /// Returns what [`Versification::check`] finds. Then the file isn't used.
    pub fn add(&mut self, owner: Numbering, file: Versification) -> Result<(), Vec<Problem>> {
        let problems = file.check(&self.lists);
        if problems.is_empty() {
            self.files.insert((owner, file.book()), file);
            Ok(())
        } else {
            Err(problems)
        }
    }

    /// What applies to an edition's text of a book, if there is a file for it.
    #[must_use]
    pub fn of(&self, edition: &Edition, book: Book) -> Option<&Versification> {
        self.files
            .get(&(Numbering::Own(edition.id.clone()), book))
            .or_else(|| self.files.get(&(edition.main_numbering(), book)))
    }
}

fn at(line: usize) -> impl Fn(ParseErrorKind) -> ParseError {
    move |kind| ParseError { line, kind }
}

/// Lines that have content, numbered, without comments.
struct Lines<'a> {
    inner: std::iter::Enumerate<std::str::Lines<'a>>,
    last: usize,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            inner: text.lines().enumerate(),
            last: 0,
        }
    }

    fn header<T, E>(
        &mut self,
        key: &str,
        form: &'static str,
        parse: impl FnOnce(&'a str) -> Result<T, E>,
    ) -> Result<T, ParseError> {
        let next = self.next();
        let error = ParseError {
            line: self.last.max(1),
            kind: ParseErrorKind::Header(form),
        };
        next.and_then(|(_, line)| line.split_once(char::is_whitespace))
            .filter(|(found, _)| *found == key)
            .and_then(|(_, value)| parse(value.trim_start()).ok())
            .ok_or(error)
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = (usize, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        for (index, line) in self.inner.by_ref() {
            self.last = index + 1;
            let content = line
                .split_once('#')
                .map_or(line, |(before, _)| before)
                .trim();
            if !content.is_empty() {
                return Some((self.last, content));
            }
        }
        None
    }
}

enum Statement {
    Verses(Vec<(Locator, Vec<PassageId>)>),
    /// One number for several verses in turn, with the passages of each.
    Repeats(Locator, Vec<Vec<PassageId>>),
    Lacks(Vec<PassageId>),
}

fn parse_statement(text: &str, home: Book) -> Result<Statement, ParseErrorKind> {
    if let Some(passages) = text.strip_prefix("lacks ") {
        return Ok(Statement::Lacks(parse_passages(passages, home)?));
    }
    if let Some((verses, passages)) = text.split_once('=') {
        let verses = parse_ranges(verses)?;
        let passages = parse_passages(passages, home)?;
        if verses.len() != passages.len() {
            return Err(ParseErrorKind::Unequal {
                verses: verses.len(),
                passages: passages.len(),
            });
        }
        let pairs = verses
            .into_iter()
            .zip(passages.into_iter().map(|passage| vec![passage]));
        return Ok(Statement::Verses(pairs.collect()));
    }
    if let Some((verse, passages)) = text.split_once(" covers ") {
        let passages = parse_passages(passages, home)?;
        return Ok(Statement::Verses(vec![(single(verse)?, passages)]));
    }
    if let Some((verse, groups)) = text.split_once(" repeats ") {
        let groups = groups.split('|').map(|group| parse_passages(group, home));
        return Ok(Statement::Repeats(
            single(verse)?,
            groups.collect::<Result<_, _>>()?,
        ));
    }
    Err(ParseErrorKind::Statement)
}

fn single(verse: &str) -> Result<Locator, ParseErrorKind> {
    let mut verses = parse_ranges(verse)?;
    match (verses.pop(), verses.is_empty()) {
        (Some(verse), true) => Ok(verse),
        _ => Err(ParseErrorKind::SeveralVerses),
    }
}

/// Passage ranges, each optionally preceded by the code of another book's list.
fn parse_passages(text: &str, home: Book) -> Result<Vec<PassageId>, ParseErrorKind> {
    let mut passages = Vec::new();
    for item in text.split(',') {
        let item = item.trim();
        let (list, range) = match item.split_once(' ') {
            None => (home, item),
            Some((code, range)) => {
                let book = code
                    .parse()
                    .map_err(|error| ParseErrorKind::Reference(ReferenceError::Book(error)))?;
                (book, range.trim_start())
            }
        };
        passages.extend(
            parse_range(range)?
                .into_iter()
                .map(|locator| PassageId { list, locator }),
        );
    }
    Ok(passages)
}

fn parse_ranges(text: &str) -> Result<Vec<Locator>, ParseErrorKind> {
    let mut locators = Vec::new();
    for item in text.split(',') {
        locators.extend(parse_range(item.trim())?);
    }
    Ok(locators)
}

/// `51:3`, `51:3-21`, or `2:35a-o` for verses whose letters are printed.
fn parse_range(text: &str) -> Result<Vec<Locator>, ParseErrorKind> {
    let Some((first, end)) = text.split_once('-') else {
        return Ok(vec![text.parse().map_err(ParseErrorKind::Reference)?]);
    };
    let first: Locator = first.parse().map_err(ParseErrorKind::Reference)?;
    let error = || ParseErrorKind::Range(text.to_owned());
    if first.part().is_some() {
        return Err(error());
    }
    let labels: Vec<Label> = match first.labels().last() {
        Some(&Label::Number(start, None)) => match end.parse() {
            Ok(Label::Number(end, None)) if start < end => (start..=end)
                .map(|number| Label::Number(number, None))
                .collect(),
            _ => return Err(error()),
        },
        Some(&Label::Number(number, Some(start))) => match end.as_bytes() {
            [end @ b'a'..=b'z'] if start < char::from(*end) => (start..=char::from(*end))
                .map(|suffix| Label::Number(number, Some(suffix)))
                .collect(),
            _ => return Err(error()),
        },
        _ => return Err(error()),
    };
    Ok(labels
        .into_iter()
        .map(|label| first.with_last(label))
        .collect())
}

impl fmt::Display for PassageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.list, self.locator)
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            ParseErrorKind::Header(form) => write!(f, "expected \"{form}\""),
            ParseErrorKind::Statement => {
                f.write_str("expected \"=\", \"covers\", \"repeats\" or \"lacks\"")
            }
            ParseErrorKind::Reference(error) => error.fmt(f),
            ParseErrorKind::Range(range) => write!(f, "invalid range {range:?}"),
            ParseErrorKind::Unequal { verses, passages } => {
                write!(
                    f,
                    "{verses} verses can't be paired with {passages} passages"
                )
            }
            ParseErrorKind::SeveralVerses => {
                f.write_str("\"covers\" and \"repeats\" take a single verse")
            }
            ParseErrorKind::RepeatedVerse(verse) => write!(f, "verse {verse} appears twice"),
            ParseErrorKind::RepeatedPassage(passage) => {
                write!(f, "passage {passage} appears twice")
            }
        }
    }
}

impl std::error::Error for ParseError {}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::MissingList(book) => write!(f, "there is no passage list for {book}"),
            Problem::UnknownPassage { line, passage } => {
                write!(f, "line {line}: passage {passage} is not in the list")
            }
            Problem::Unaccounted(passage) => {
                write!(
                    f,
                    "passage {passage} is neither covered nor marked as lacking"
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists(texts: &[&str]) -> HashMap<Book, PassageList> {
        texts
            .iter()
            .map(|text| PassageList::parse(text).unwrap())
            .map(|list| (list.book(), list))
            .collect()
    }

    fn file(body: &str) -> String {
        format!("versification test\nbook PSA\npassages PSA\n{body}")
    }

    fn kind(body: &str) -> ParseErrorKind {
        Versification::parse(&file(body)).unwrap_err().kind
    }

    fn passages_of(versification: &Versification, verse: &str) -> Vec<String> {
        let locator = verse.parse().unwrap();
        let verse = versification
            .verses()
            .iter()
            .find(|verse| verse.locator == locator)
            .unwrap();
        verse.passages.iter().map(ToString::to_string).collect()
    }

    /// Psalm 51 has its two-verse heading numbered in Hebrew, unnumbered in the
    /// KJV, and is Psalm 50 in Greek.
    #[test]
    fn psalm_51_matches_across_three_numberings() {
        let lists = lists(&["passages PSA\n51:1-21"]);
        let parse = |body| {
            let versification = Versification::parse(&file(body)).unwrap();
            assert_eq!(versification.check(&lists), []);
            versification
        };
        let hebrew = parse("51:1-21 = 51:1-21");
        let kjv = parse("51:title covers 51:1-2\n51:1-19 = 51:3-21");
        let greek = parse("50:1-21 = 51:1-21");

        assert_eq!(passages_of(&kjv, "51:1"), ["PSA 51:3"]);
        assert_eq!(passages_of(&kjv, "51:1"), passages_of(&hebrew, "51:3"));
        assert_eq!(passages_of(&kjv, "51:1"), passages_of(&greek, "50:3"));
        assert_eq!(passages_of(&kjv, "51:title"), ["PSA 51:1", "PSA 51:2"]);
    }

    /// Hebrew and Greek Esther share a list, and the Hebrew lacks Addition A.
    #[test]
    fn versions_of_a_book_share_passages() {
        let lists = lists(&["passages EST\nA:1-17\n1:1-3"]);
        let hebrew = "versification h\nbook EST\npassages EST\nlacks A:1-17\n1:1-3 = 1:1-3";
        let greek = "versification g\nbook ESG\npassages EST\nA:1-17 = A:1-17\n1:1-3 = 1:1-3";
        let hebrew = Versification::parse(hebrew).unwrap();
        let greek = Versification::parse(greek).unwrap();
        assert_eq!(hebrew.check(&lists), []);
        assert_eq!(greek.check(&lists), []);
        assert_eq!(hebrew.lacks().count(), 17);
        assert_eq!(greek.book(), Book::GreekEsther);
        assert_eq!(passages_of(&hebrew, "1:1"), passages_of(&greek, "1:1"));
    }

    #[test]
    fn another_books_passages_need_not_be_complete() {
        let lists = lists(&["passages 1ES\n3:1-2", "passages 2CH\n35:1-27"]);
        let text = "versification g\nbook 1ES\npassages 1ES\n1:1-2 = 2CH 35:1-2\n3:1-2 = 3:1-2";
        let esdras = Versification::parse(text).unwrap();
        assert_eq!(esdras.check(&lists), []);
        assert_eq!(passages_of(&esdras, "1:1"), ["2CH 35:1"]);
    }

    #[test]
    fn verses_keep_the_editions_order() {
        let versification = Versification::parse(&file("9:1 = 2:1\n3:1 = 1:1")).unwrap();
        let order: Vec<_> = versification
            .verses()
            .iter()
            .map(|v| v.locator.to_string())
            .collect();
        assert_eq!(order, ["9:1", "3:1"]);
    }

    #[test]
    fn a_chapter_finds_its_verses_in_other_chapters() {
        let lead = Versification::parse(&file("1:1-2 = 1:1-2\n2:1-2 = 2:1-2")).unwrap();
        let other = "9:1 = 9:1\n1:1 = 1:1\n1:2 = 9:2\n1:3 covers 1:2, 2:1\n3:1 = 2:2\n3:2 = 9:3";
        let other = Versification::parse(&file(other)).unwrap();
        let found = |chapter| {
            let verses = lead.matching(Label::Number(chapter, None), &other);
            let verses = verses.iter().map(|verse| verse.locator.to_string());
            verses.collect::<Vec<_>>()
        };
        // 9:1, 1:2 and 3:2 are only in the other.
        assert_eq!(found(1), ["9:1", "1:1", "1:2", "1:3"]);
        assert_eq!(found(2), ["1:3", "3:1", "3:2"]);
    }

    /// Brenton's Esther gives the number 1:1 to every verse of Addition A.
    #[test]
    fn a_number_can_be_repeated() {
        let text = file("1:1 repeats A:1 | A:2-3 | 1:1\n1:2 = 1:2");
        let versification = Versification::parse(&text).unwrap();
        let lists = lists(&["passages PSA\nA:1-3\n1:1-2"]);
        assert_eq!(versification.check(&lists), []);
        let chapter = Label::Number(1, None);
        let verse = |label: u16, nth| {
            let verse = versification.verse(chapter, Label::Number(label, None), nth)?;
            let passages = verse.passages.iter().map(|id| id.locator.to_string());
            Some((verse.nth, passages.collect::<Vec<_>>().join(" ")))
        };
        assert_eq!(verse(1, 0), Some((0, "A:1".to_owned())));
        assert_eq!(verse(1, 1), Some((1, "A:2 A:3".to_owned())));
        assert_eq!(verse(1, 2), Some((2, "1:1".to_owned())));
        assert_eq!(verse(1, 3), verse(1, 2));
        assert_eq!(verse(2, 0), Some((0, "1:2".to_owned())));
        assert_eq!(verse(3, 0), None);

        let lead = Versification::parse(&file("1:1-3 = A:1-3\n2:1-2 = 1:1-2")).unwrap();
        let found = lead.matching(chapter, &versification);
        let found: Vec<_> = found.iter().map(|verse| verse.nth).collect();
        assert_eq!(found, [0, 1]);
    }

    #[test]
    fn checks_report_every_mismatch() {
        let lists = lists(&["passages PSA\n1:1-3"]);
        let text = file("1:1 = 1:1\n1:2 = 1:9\nlacks JOB 1:1");
        let passage = |list, text: &str| PassageId {
            list,
            locator: text.parse().unwrap(),
        };
        assert_eq!(
            Versification::parse(&text).unwrap().check(&lists),
            [
                Problem::UnknownPassage {
                    line: 5,
                    passage: passage(Book::Psalms, "1:9")
                },
                Problem::MissingList(Book::Job),
                Problem::Unaccounted(passage(Book::Psalms, "1:2")),
                Problem::Unaccounted(passage(Book::Psalms, "1:3")),
            ]
        );
        let empty = Versification::parse(&file("")).unwrap();
        assert_eq!(
            empty.check(&HashMap::new()),
            [Problem::MissingList(Book::Psalms)]
        );
    }

    #[test]
    fn ranges_expand() {
        let expand = |text| {
            let range = parse_ranges(text)?;
            Ok::<_, ParseErrorKind>(range.iter().map(ToString::to_string).collect::<Vec<_>>())
        };
        assert_eq!(expand("2:3-5").unwrap(), ["2:3", "2:4", "2:5"]);
        assert_eq!(
            expand("2:35, 2:35a-c").unwrap(),
            ["2:35", "2:35a", "2:35b", "2:35c"]
        );
        assert_eq!(expand("7-8").unwrap(), ["7", "8"]);
        assert_eq!(expand("13:6!a, 13:6!b").unwrap(), ["13:6!a", "13:6!b"]);
        for text in [
            "2:5-3", "2:5-5", "2:5-", "-5", "2:1-3:4", "2:1!a-3", "2:1a-3", "A-C", "1-2-3", "1,,2",
        ] {
            assert!(expand(text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn mistakes_are_reported_with_their_line() {
        assert_eq!(
            kind("1:1-3 = 1:1-2"),
            ParseErrorKind::Unequal {
                verses: 3,
                passages: 2
            }
        );
        assert_eq!(kind("1:1-2 covers 1:1"), ParseErrorKind::SeveralVerses);
        assert_eq!(
            kind("1:1-2 repeats 1:1 | 1:2"),
            ParseErrorKind::SeveralVerses
        );
        assert!(matches!(
            kind("1:1 repeats 1:1 |"),
            ParseErrorKind::Reference(_)
        ));
        assert!(matches!(
            kind("1:1 repeats 1:1 | 1:1"),
            ParseErrorKind::RepeatedPassage(_)
        ));
        assert!(matches!(
            kind("1:1 repeats 1:1 | 1:2\n1:1 = 1:3"),
            ParseErrorKind::RepeatedVerse(_)
        ));
        assert_eq!(kind("1:1"), ParseErrorKind::Statement);
        assert!(matches!(
            kind("1:1 = 1:1\n1:1 = 1:2"),
            ParseErrorKind::RepeatedVerse(_)
        ));
        assert!(matches!(
            kind("1:1 = 1:1\n1:2 = 1:1"),
            ParseErrorKind::RepeatedPassage(_)
        ));
        assert!(matches!(
            kind("1:1 = 1:1\nlacks 1:1"),
            ParseErrorKind::RepeatedPassage(_)
        ));

        let text = "# heading\n\nversification test\nbook PSA\npassages PSA\n\n1:1 = 1:x";
        let error = Versification::parse(text).unwrap_err();
        assert_eq!(error.to_string(), "line 7: invalid chapter or verse \"x\"");
    }

    #[test]
    fn headers_are_required_in_order() {
        for (text, line) in [
            ("", 1),
            ("versification", 1),
            ("versification two words", 1),
            ("book PSA\nversification test", 1),
            ("versification test\n\nbook XXX", 3),
            ("versification test\nbook PSA\n1:1 = 1:1", 3),
            ("versification test\nbook PSA", 2),
        ] {
            let error = Versification::parse(text).unwrap_err();
            assert_eq!(error.line, line, "{text:?}");
            assert!(matches!(error.kind, ParseErrorKind::Header(_)), "{text:?}");
        }
    }

    /// Cuts and alters a valid file at every character. Errors are fine; the
    /// parser must not panic.
    #[test]
    fn damaged_files_do_not_panic() {
        let text = file(
            "51:title covers 51:1-2 # é\n51:1-19 = 51:3-21\n2:35a-c = JOB 1:1-3\n3:1 repeats 3:1 | 3:2-3",
        );
        for (index, character) in text.char_indices() {
            let (before, rest) = text.split_at(index);
            let after = &rest[character.len_utf8()..];
            let _ = Versification::parse(before);
            for replacement in ["", "-", "=", ",", "!", ":", " ", "\n", "9", "é", "א"] {
                let damaged = format!("{before}{replacement}{after}");
                let _ = Versification::parse(&damaged);
                let _ = PassageList::parse(&damaged);
            }
        }
    }
}
