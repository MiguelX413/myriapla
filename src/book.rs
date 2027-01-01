//! The books the program knows, independent of any tradition's order.

use std::fmt;
use std::str::FromStr;

macro_rules! books {
    ($($variant:ident $code:literal $name:literal,)*) => {
        /// A book, or one version of a book that survives in several.
        ///
        /// Hebrew and Greek Esther are separate books because their texts differ
        /// too much to share one set of references. Variants are in no
        /// tradition's order; see [`crate::arrangement`] for those.
        ///
        /// Anything that some tradition counts as a book of its own is one here, such
        /// as Psalm 151 or Susanna. An arrangement can join them to other books.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Book { $($variant,)* }

        impl Book {
            pub const ALL: &[Book] = &[$(Book::$variant,)*];

            /// The three-character code used by USFM.
            pub const fn code(self) -> &'static str {
                match self { $(Book::$variant => $code,)* }
            }

            pub const fn name(self) -> &'static str {
                match self { $(Book::$variant => $name,)* }
            }
        }
    };
}

books! {
    Genesis "GEN" "Genesis",
    Exodus "EXO" "Exodus",
    Leviticus "LEV" "Leviticus",
    Numbers "NUM" "Numbers",
    Deuteronomy "DEU" "Deuteronomy",
    Joshua "JOS" "Joshua",
    Judges "JDG" "Judges",
    Ruth "RUT" "Ruth",
    Samuel1 "1SA" "1 Samuel",
    Samuel2 "2SA" "2 Samuel",
    Kings1 "1KI" "1 Kings",
    Kings2 "2KI" "2 Kings",
    Chronicles1 "1CH" "1 Chronicles",
    Chronicles2 "2CH" "2 Chronicles",
    Ezra "EZR" "Ezra",
    Nehemiah "NEH" "Nehemiah",
    Esther "EST" "Esther",
    Job "JOB" "Job",
    Psalms "PSA" "Psalms",
    Proverbs "PRO" "Proverbs",
    Ecclesiastes "ECC" "Ecclesiastes",
    SongOfSongs "SNG" "Song of Songs",
    Isaiah "ISA" "Isaiah",
    Jeremiah "JER" "Jeremiah",
    Lamentations "LAM" "Lamentations",
    Ezekiel "EZK" "Ezekiel",
    Daniel "DAN" "Daniel",
    Hosea "HOS" "Hosea",
    Joel "JOL" "Joel",
    Amos "AMO" "Amos",
    Obadiah "OBA" "Obadiah",
    Jonah "JON" "Jonah",
    Micah "MIC" "Micah",
    Nahum "NAM" "Nahum",
    Habakkuk "HAB" "Habakkuk",
    Zephaniah "ZEP" "Zephaniah",
    Haggai "HAG" "Haggai",
    Zechariah "ZEC" "Zechariah",
    Malachi "MAL" "Malachi",
    Tobit "TOB" "Tobit",
    Judith "JDT" "Judith",
    GreekEsther "ESG" "Greek Esther",
    AdditionsToEsther "ADE" "Additions to Esther",
    Wisdom "WIS" "Wisdom of Solomon",
    Sirach "SIR" "Sirach",
    Baruch "BAR" "Baruch",
    LetterOfJeremiah "LJE" "Letter of Jeremiah",
    PrayerOfAzariah "S3Y" "Prayer of Azariah and Song of the Three",
    Susanna "SUS" "Susanna",
    Bel "BEL" "Bel and the Dragon",
    GreekDaniel "DAG" "Greek Daniel",
    Maccabees1 "1MA" "1 Maccabees",
    Maccabees2 "2MA" "2 Maccabees",
    Maccabees3 "3MA" "3 Maccabees",
    Maccabees4 "4MA" "4 Maccabees",
    Esdras1 "1ES" "1 Esdras",
    Esdras2 "2ES" "2 Esdras",
    PrayerOfManasseh "MAN" "Prayer of Manasseh",
    Psalm151 "PS2" "Psalm 151",
    Matthew "MAT" "Matthew",
    Mark "MRK" "Mark",
    Luke "LUK" "Luke",
    John "JHN" "John",
    Acts "ACT" "Acts",
    Romans "ROM" "Romans",
    Corinthians1 "1CO" "1 Corinthians",
    Corinthians2 "2CO" "2 Corinthians",
    Galatians "GAL" "Galatians",
    Ephesians "EPH" "Ephesians",
    Philippians "PHP" "Philippians",
    Colossians "COL" "Colossians",
    Thessalonians1 "1TH" "1 Thessalonians",
    Thessalonians2 "2TH" "2 Thessalonians",
    Timothy1 "1TI" "1 Timothy",
    Timothy2 "2TI" "2 Timothy",
    Titus "TIT" "Titus",
    Philemon "PHM" "Philemon",
    Hebrews "HEB" "Hebrews",
    James "JAS" "James",
    Peter1 "1PE" "1 Peter",
    Peter2 "2PE" "2 Peter",
    John1 "1JN" "1 John",
    John2 "2JN" "2 John",
    John3 "3JN" "3 John",
    Jude "JUD" "Jude",
    Revelation "REV" "Revelation",
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownBook(pub String);

impl fmt::Display for UnknownBook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown book code {:?}", self.0)
    }
}

impl std::error::Error for UnknownBook {}

impl FromStr for Book {
    type Err = UnknownBook;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Book::ALL
            .iter()
            .copied()
            .find(|book| book.code() == s)
            .ok_or_else(|| UnknownBook(s.to_owned()))
    }
}

impl fmt::Display for Book {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn codes_are_unique_and_parse_back() {
        let codes: HashSet<_> = Book::ALL.iter().map(|book| book.code()).collect();
        assert_eq!(codes.len(), Book::ALL.len());
        for &book in Book::ALL {
            assert_eq!(book.code().len(), 3);
            assert_eq!(book.code().parse(), Ok(book));
        }
    }

    #[test]
    fn unknown_codes_are_rejected() {
        for code in ["", "gen", "XXX", "Genesis"] {
            assert_eq!(code.parse::<Book>(), Err(UnknownBook(code.to_owned())));
        }
    }
}
