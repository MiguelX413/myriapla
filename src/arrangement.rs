//! How each tradition divides and orders the books.
//!
//! An arrangement only affects how books are listed. Texts, verse matching and
//! notes refer to [`Book`] and must work the same under every arrangement.

use crate::book::Book::{
    self, Acts, AdditionsToEsther, Amos, Baruch, Bel, Chronicles1, Chronicles2, Colossians,
    Corinthians1, Corinthians2, Daniel, Deuteronomy, Ecclesiastes, Ephesians, Esdras1, Esdras2,
    Esther, Exodus, Ezekiel, Ezra, Galatians, Genesis, GreekDaniel, GreekEsther, Habakkuk, Haggai,
    Hebrews, Hosea, Isaiah, James, Jeremiah, Job, Joel, John, John1, John2, John3, Jonah, Joshua,
    Jude, Judges, Judith, Kings1, Kings2, Lamentations, LetterOfJeremiah, Leviticus, Luke,
    Maccabees1, Maccabees2, Maccabees3, Maccabees4, Malachi, Mark, Matthew, Micah, Nahum, Nehemiah,
    Numbers, Obadiah, Peter1, Peter2, Philemon, Philippians, PrayerOfAzariah, PrayerOfManasseh,
    Proverbs, Psalm151, Psalms, Revelation, Romans, Ruth, Samuel1, Samuel2, Sirach, SongOfSongs,
    Susanna, Thessalonians1, Thessalonians2, Timothy1, Timothy2, Titus, Tobit, Wisdom, Zechariah,
    Zephaniah,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arrangement {
    Tanakh,
    Protestant,
    Catholic,
    EasternOrthodox,
}

/// A named group of books, possibly divided further.
#[derive(Debug)]
pub struct Division {
    pub name: &'static str,
    pub contents: Contents,
}

#[derive(Debug)]
pub enum Contents {
    Divisions(&'static [Division]),
    Entries(&'static [Entry]),
    /// One after another, for a division that has both entries and divisions.
    Sequence(&'static [Contents]),
}

/// One line in a list of books.
///
/// An entry can stand for several [`Book`]s: a Catholic Daniel includes Susanna,
/// and "Esther" opens whichever version an edition has. How an edition itself
/// divides its books makes no difference.
#[derive(Debug)]
pub struct Entry {
    pub name: &'static str,
    /// Versions of the same book, the preferred one first.
    pub books: &'static [Book],
    /// Books that this tradition counts as part of the entry.
    pub joined: &'static [Joined],
}

/// A book that is read as chapters of another, as Susanna is Daniel 13 in Catholic
/// Bibles.
#[derive(Debug, PartialEq, Eq)]
pub struct Joined {
    pub book: Book,
    pub place: Place,
    /// The number its first chapter has there. Without one it goes by its name.
    pub number: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Before,
    /// After the chapter with this number.
    AfterChapter(u16),
    /// After the last chapter, and after books joined there earlier.
    End,
}

impl Arrangement {
    pub const ALL: &[Arrangement] = &[
        Arrangement::Tanakh,
        Arrangement::Protestant,
        Arrangement::Catholic,
        Arrangement::EasternOrthodox,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Arrangement::Tanakh => "Tanakh",
            Arrangement::Protestant => "Protestant",
            Arrangement::Catholic => "Catholic",
            Arrangement::EasternOrthodox => "Eastern Orthodox",
        }
    }

    #[must_use]
    pub const fn divisions(self) -> &'static [Division] {
        match self {
            Arrangement::Tanakh => TANAKH,
            Arrangement::Protestant => PROTESTANT,
            Arrangement::Catholic => CATHOLIC,
            Arrangement::EasternOrthodox => EASTERN_ORTHODOX,
        }
    }

    /// Every entry in reading order.
    #[must_use]
    pub fn entries(self) -> Vec<&'static Entry> {
        fn collect(contents: &'static Contents, entries: &mut Vec<&'static Entry>) {
            match contents {
                Contents::Divisions(divisions) => {
                    for division in *divisions {
                        collect(&division.contents, entries);
                    }
                }
                Contents::Entries(inner) => entries.extend(*inner),
                Contents::Sequence(parts) => {
                    for part in *parts {
                        collect(part, entries);
                    }
                }
            }
        }
        let mut entries = Vec::new();
        for division in self.divisions() {
            collect(&division.contents, &mut entries);
        }
        entries
    }

    /// Books this arrangement leaves out. They are listed after it so that every
    /// text stays reachable.
    #[must_use]
    pub fn other_books(self) -> Vec<Book> {
        let entries = self.entries();
        Book::ALL
            .iter()
            .copied()
            .filter(|book| !entries.iter().any(|entry| entry.includes(*book)))
            .collect()
    }
}

impl Entry {
    #[must_use]
    pub fn includes(&self, book: Book) -> bool {
        self.books.contains(&book) || self.joined.iter().any(|joined| joined.book == book)
    }
}

/// An entry for each book, under the book's usual name.
macro_rules! each {
    ($($book:ident),* $(,)?) => {
        Contents::Entries(&[$(book(&[$book])),*])
    };
}

const fn joined(book: Book, place: Place, number: Option<u16>) -> Joined {
    Joined {
        book,
        place,
        number,
    }
}

const fn entry(name: &'static str, books: &'static [Book]) -> Entry {
    Entry {
        name,
        books,
        joined: &[],
    }
}

const fn book(book: &'static [Book]) -> Entry {
    Entry {
        name: book[0].name(),
        books: book,
        joined: &[],
    }
}

const fn division(name: &'static str, contents: Contents) -> Division {
    Division { name, contents }
}

/// The order of the JPS 1917 table of contents. The Leningrad Codex itself has a
/// different order in the Writings, beginning with Chronicles.
///
/// The groups are the traditional ones. Samuel, Kings, the Twelve, Ezra–Nehemiah and
/// Chronicles each count as one book, which makes 24.
const TANAKH: &[Division] = &[
    division(
        "Law (Torah)",
        each![Genesis, Exodus, Leviticus, Numbers, Deuteronomy],
    ),
    division(
        "Prophets (Neviʾim)",
        Contents::Divisions(&[
            division(
                "Former Prophets (Rishonim)",
                Contents::Sequence(&[
                    each![Joshua, Judges],
                    Contents::Divisions(&[
                        division("Samuel", each![Samuel1, Samuel2]),
                        division("Kings", each![Kings1, Kings2]),
                    ]),
                ]),
            ),
            division(
                "Latter Prophets (Aḥaronim)",
                Contents::Sequence(&[
                    each![Isaiah, Jeremiah, Ezekiel],
                    Contents::Divisions(&[division(
                        "The Twelve (Trei ʿAsar)",
                        each![
                            Hosea, Joel, Amos, Obadiah, Jonah, Micah, Nahum, Habakkuk, Zephaniah,
                            Haggai, Zechariah, Malachi,
                        ],
                    )]),
                ]),
            ),
        ]),
    ),
    division(
        "Writings (Ketuvim)",
        Contents::Sequence(&[
            Contents::Divisions(&[
                division("Poetic Books (Sifrei Emet)", each![Psalms, Proverbs, Job]),
                division(
                    "Five Scrolls (Ḥamesh Megillot)",
                    each![SongOfSongs, Ruth, Lamentations, Ecclesiastes, Esther],
                ),
            ]),
            each![Daniel],
            Contents::Divisions(&[
                division("Ezra–Nehemiah", each![Ezra, Nehemiah]),
                division("Chronicles", each![Chronicles1, Chronicles2]),
            ]),
        ]),
    ),
];

const PENTATEUCH: Division = division(
    "Pentateuch",
    each![Genesis, Exodus, Leviticus, Numbers, Deuteronomy],
);

const NEW_TESTAMENT: Division = division(
    "New Testament",
    Contents::Divisions(&[
        division("Gospels", each![Matthew, Mark, Luke, John]),
        division("Acts of the Apostles", each![Acts]),
        division(
            "Letters",
            each![
                Romans,
                Corinthians1,
                Corinthians2,
                Galatians,
                Ephesians,
                Philippians,
                Colossians,
                Thessalonians1,
                Thessalonians2,
                Timothy1,
                Timothy2,
                Titus,
                Philemon,
                Hebrews,
                James,
                Peter1,
                Peter2,
                John1,
                John2,
                John3,
                Jude,
            ],
        ),
        division("Revelation", each![Revelation]),
    ]),
);

/// The order of the King James Version, including its Apocrypha.
const PROTESTANT: &[Division] = &[
    division(
        "Old Testament",
        Contents::Divisions(&[
            PENTATEUCH,
            division(
                "Historical Books",
                each![
                    Joshua,
                    Judges,
                    Ruth,
                    Samuel1,
                    Samuel2,
                    Kings1,
                    Kings2,
                    Chronicles1,
                    Chronicles2,
                    Ezra,
                    Nehemiah,
                    Esther,
                ],
            ),
            division(
                "Poetical and Wisdom Books",
                each![Job, Psalms, Proverbs, Ecclesiastes, SongOfSongs],
            ),
            division(
                "Prophetic Books",
                Contents::Entries(&[
                    book(&[Isaiah]),
                    book(&[Jeremiah]),
                    book(&[Lamentations]),
                    book(&[Ezekiel]),
                    entry("Daniel", &[Daniel, GreekDaniel]),
                    book(&[Hosea]),
                    book(&[Joel]),
                    book(&[Amos]),
                    book(&[Obadiah]),
                    book(&[Jonah]),
                    book(&[Micah]),
                    book(&[Nahum]),
                    book(&[Habakkuk]),
                    book(&[Zephaniah]),
                    book(&[Haggai]),
                    book(&[Zechariah]),
                    book(&[Malachi]),
                ]),
            ),
        ]),
    ),
    division(
        "Apocrypha",
        Contents::Entries(&[
            book(&[Esdras1]),
            book(&[Esdras2]),
            book(&[Tobit]),
            book(&[Judith]),
            entry("Greek Esther", &[GreekEsther, AdditionsToEsther]),
            book(&[Wisdom]),
            book(&[Sirach]),
            WHOLE_BARUCH,
            book(&[PrayerOfAzariah]),
            book(&[Susanna]),
            book(&[Bel]),
            book(&[PrayerOfManasseh]),
            book(&[Maccabees1]),
            book(&[Maccabees2]),
        ]),
    ),
    NEW_TESTAMENT,
];

const WHOLE_BARUCH: Entry = Entry {
    name: "Baruch",
    books: &[Baruch],
    joined: &[joined(LetterOfJeremiah, Place::End, Some(6))],
};

/// The Greek versions come first here because they have the whole text that the
/// tradition reads, if an edition has both.
const WHOLE_ESTHER: Entry = Entry {
    name: "Esther",
    books: &[GreekEsther, Esther],
    joined: &[joined(AdditionsToEsther, Place::End, None)],
};

/// The Prayer of Azariah belongs inside chapter 3, where the Greek versions have it.
const AZARIAH_IN_DANIEL: Joined = joined(PrayerOfAzariah, Place::AfterChapter(3), None);

const CATHOLIC_DANIEL: Entry = Entry {
    name: "Daniel",
    books: &[GreekDaniel, Daniel],
    joined: &[
        AZARIAH_IN_DANIEL,
        joined(Susanna, Place::End, Some(13)),
        joined(Bel, Place::End, Some(14)),
    ],
};

const ORTHODOX_DANIEL: Entry = Entry {
    name: "Daniel",
    books: &[GreekDaniel, Daniel],
    joined: &[
        joined(Susanna, Place::Before, None),
        AZARIAH_IN_DANIEL,
        joined(Bel, Place::End, None),
    ],
};

/// The order of the New American Bible, Revised Edition.
const CATHOLIC: &[Division] = &[
    division(
        "Old Testament",
        Contents::Divisions(&[
            PENTATEUCH,
            division(
                "Historical Books",
                Contents::Entries(&[
                    book(&[Joshua]),
                    book(&[Judges]),
                    book(&[Ruth]),
                    book(&[Samuel1]),
                    book(&[Samuel2]),
                    book(&[Kings1]),
                    book(&[Kings2]),
                    book(&[Chronicles1]),
                    book(&[Chronicles2]),
                    book(&[Ezra]),
                    book(&[Nehemiah]),
                    book(&[Tobit]),
                    book(&[Judith]),
                    WHOLE_ESTHER,
                    book(&[Maccabees1]),
                    book(&[Maccabees2]),
                ]),
            ),
            division(
                "Poetical and Wisdom Books",
                each![
                    Job,
                    Psalms,
                    Proverbs,
                    Ecclesiastes,
                    SongOfSongs,
                    Wisdom,
                    Sirach
                ],
            ),
            division(
                "Prophetic Books",
                Contents::Entries(&[
                    book(&[Isaiah]),
                    book(&[Jeremiah]),
                    book(&[Lamentations]),
                    WHOLE_BARUCH,
                    book(&[Ezekiel]),
                    CATHOLIC_DANIEL,
                    book(&[Hosea]),
                    book(&[Joel]),
                    book(&[Amos]),
                    book(&[Obadiah]),
                    book(&[Jonah]),
                    book(&[Micah]),
                    book(&[Nahum]),
                    book(&[Habakkuk]),
                    book(&[Zephaniah]),
                    book(&[Haggai]),
                    book(&[Zechariah]),
                    book(&[Malachi]),
                ]),
            ),
        ]),
    ),
    NEW_TESTAMENT,
];

/// The order of Greek Orthodox Bibles, with their appendix.
const EASTERN_ORTHODOX: &[Division] = &[
    division(
        "Old Testament",
        Contents::Divisions(&[
            PENTATEUCH,
            division(
                "Historical Books",
                Contents::Entries(&[
                    book(&[Joshua]),
                    book(&[Judges]),
                    book(&[Ruth]),
                    entry("1 Kingdoms (1 Samuel)", &[Samuel1]),
                    entry("2 Kingdoms (2 Samuel)", &[Samuel2]),
                    entry("3 Kingdoms (1 Kings)", &[Kings1]),
                    entry("4 Kingdoms (2 Kings)", &[Kings2]),
                    book(&[Chronicles1]),
                    book(&[Chronicles2]),
                    book(&[Esdras1]),
                    book(&[Ezra]),
                    book(&[Nehemiah]),
                    book(&[Tobit]),
                    book(&[Judith]),
                    WHOLE_ESTHER,
                    book(&[Maccabees1]),
                    book(&[Maccabees2]),
                    book(&[Maccabees3]),
                ]),
            ),
            division(
                "Poetical and Wisdom Books",
                Contents::Entries(&[
                    Entry {
                        name: "Psalms",
                        books: &[Psalms],
                        joined: &[joined(Psalm151, Place::End, Some(151))],
                    },
                    book(&[Job]),
                    book(&[Proverbs]),
                    book(&[Ecclesiastes]),
                    book(&[SongOfSongs]),
                    book(&[Wisdom]),
                    book(&[Sirach]),
                ]),
            ),
            division(
                "Prophetic Books",
                Contents::Entries(&[
                    book(&[Hosea]),
                    book(&[Amos]),
                    book(&[Micah]),
                    book(&[Joel]),
                    book(&[Obadiah]),
                    book(&[Jonah]),
                    book(&[Nahum]),
                    book(&[Habakkuk]),
                    book(&[Zephaniah]),
                    book(&[Haggai]),
                    book(&[Zechariah]),
                    book(&[Malachi]),
                    book(&[Isaiah]),
                    book(&[Jeremiah]),
                    book(&[Baruch]),
                    book(&[Lamentations]),
                    book(&[LetterOfJeremiah]),
                    book(&[Ezekiel]),
                    ORTHODOX_DANIEL,
                ]),
            ),
            division("Appendix", each![Maccabees4, PrayerOfManasseh]),
        ]),
    ),
    NEW_TESTAMENT,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn names(divisions: &[Division]) -> Vec<&'static str> {
        divisions.iter().map(|division| division.name).collect()
    }

    fn inner(division: &Division) -> &'static [Division] {
        match division.contents {
            Contents::Divisions(inner) => inner,
            _ => panic!("{} isn't made of divisions alone", division.name),
        }
    }

    fn entry_named(arrangement: Arrangement, name: &str) -> &'static Entry {
        arrangement
            .entries()
            .into_iter()
            .find(|entry| entry.name == name)
            .unwrap()
    }

    #[test]
    fn every_book_is_listed_once_or_left_over() {
        for &arrangement in Arrangement::ALL {
            let mut books = arrangement.other_books();
            books.extend(arrangement.entries().iter().flat_map(|entry| entry.books));
            books.extend(
                arrangement
                    .entries()
                    .iter()
                    .flat_map(|entry| entry.joined.iter().map(|joined| &joined.book)),
            );
            assert_eq!(books.len(), Book::ALL.len(), "{arrangement:?}");
            for book in Book::ALL {
                assert!(books.contains(book), "{arrangement:?} lost {book}");
            }
        }
    }

    #[test]
    fn divisions_follow_each_tradition() {
        assert_eq!(
            names(Arrangement::Tanakh.divisions()),
            ["Law (Torah)", "Prophets (Neviʾim)", "Writings (Ketuvim)"]
        );
        assert_eq!(
            names(Arrangement::Protestant.divisions()),
            ["Old Testament", "Apocrypha", "New Testament"]
        );
        for arrangement in [Arrangement::Catholic, Arrangement::EasternOrthodox] {
            assert_eq!(
                names(arrangement.divisions()),
                ["Old Testament", "New Testament"]
            );
        }
        for arrangement in [
            Arrangement::Protestant,
            Arrangement::Catholic,
            Arrangement::EasternOrthodox,
        ] {
            let divisions = arrangement.divisions();
            assert_eq!(
                names(inner(&divisions[0]))[..4],
                [
                    "Pentateuch",
                    "Historical Books",
                    "Poetical and Wisdom Books",
                    "Prophetic Books"
                ]
            );
            assert_eq!(
                names(inner(divisions.last().unwrap())),
                ["Gospels", "Acts of the Apostles", "Letters", "Revelation"]
            );
        }
    }

    /// Names with their depth, without the entries of single books.
    fn outline(contents: &Contents, depth: usize, found: &mut Vec<String>) {
        match contents {
            Contents::Divisions(divisions) => {
                for division in *divisions {
                    found.push(format!("{}{}", "-".repeat(depth), division.name));
                    outline(&division.contents, depth + 1, found);
                }
            }
            Contents::Entries(_) => {}
            Contents::Sequence(parts) => {
                for part in *parts {
                    outline(part, depth, found);
                }
            }
        }
    }

    #[test]
    fn tanakh_has_the_traditional_groups_and_order() {
        let mut found = Vec::new();
        outline(&Contents::Divisions(TANAKH), 0, &mut found);
        assert_eq!(
            found,
            [
                "Law (Torah)",
                "Prophets (Neviʾim)",
                "-Former Prophets (Rishonim)",
                "--Samuel",
                "--Kings",
                "-Latter Prophets (Aḥaronim)",
                "--The Twelve (Trei ʿAsar)",
                "Writings (Ketuvim)",
                "-Poetic Books (Sifrei Emet)",
                "-Five Scrolls (Ḥamesh Megillot)",
                "-Ezra–Nehemiah",
                "-Chronicles",
            ]
        );
        let entries = Arrangement::Tanakh.entries();
        let books: Vec<_> = entries.iter().map(|entry| entry.books[0]).collect();
        // 24 by the traditional count: these are four pairs and the Twelve.
        assert_eq!(books.len() - 4 - 11, 24);
        assert_eq!(books[7..11], [Samuel1, Samuel2, Kings1, Kings2]);
        assert_eq!(books[33..36], [Esther, Daniel, Ezra]);
    }

    #[test]
    fn entry_counts_match_the_printed_bibles() {
        let count = |arrangement: Arrangement| arrangement.entries().len();
        assert_eq!(count(Arrangement::Tanakh), 39);
        assert_eq!(count(Arrangement::Protestant), 39 + 14 + 27);
        assert_eq!(count(Arrangement::Catholic), 46 + 27);
        assert_eq!(count(Arrangement::EasternOrthodox), 49 + 2 + 27);
    }

    #[test]
    fn esther_appears_as_each_tradition_has_it() {
        assert_eq!(entry_named(Arrangement::Tanakh, "Esther").books, [Esther]);
        assert_eq!(
            entry_named(Arrangement::Protestant, "Esther").books,
            [Esther]
        );
        assert_eq!(
            entry_named(Arrangement::Protestant, "Greek Esther").books,
            [GreekEsther, AdditionsToEsther]
        );
        for arrangement in [Arrangement::Catholic, Arrangement::EasternOrthodox] {
            let books = entry_named(arrangement, "Esther").books;
            assert!(books.contains(&Esther) && books.contains(&GreekEsther));
        }
        assert!(Arrangement::Tanakh.other_books().contains(&GreekEsther));
    }
}
