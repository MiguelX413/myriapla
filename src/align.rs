//! Lines up the verses of several editions.

use crate::book::Book;
use crate::library::Numbering;
use crate::reference::Label;
use crate::versification::PassageId;
use std::collections::HashMap;

/// Where an edition prints a verse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VerseNumber {
    pub chapter: Label,
    pub label: Label,
}

/// What a verse is matched by.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Passage(PassageId),
    /// For verses that no versification file mentions. The numbers of different
    /// numberings never match.
    Number(Numbering, Book, VerseNumber),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub number: VerseNumber,
    /// Never empty.
    pub keys: Vec<Key>,
    pub text: String,
}

/// Verses that belong together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The verses of each edition, in the order given to [`align`]. Empty if the
    /// edition lacks them, several if other editions have them as one.
    pub verses: Vec<Vec<Line>>,
}

/// A key, and which of its repeated occurrences.
type Occurrence = (Key, usize);

/// Verses with a key in common share a row. Rows follow the first edition. A verse it
/// lacks comes immediately after the verse that precedes it in the edition that has
/// it, without sorting by label.
#[must_use]
pub fn align(editions: &[Vec<Line>]) -> Vec<Row> {
    let mut rows: Vec<(Vec<Occurrence>, Row)> = Vec::new();
    let repeats = comparable_repeats(editions);
    for (column, lines) in editions.iter().enumerate() {
        let mut seen: HashMap<&Key, usize> = HashMap::new();
        let mut next = 0;
        for line in lines {
            let keys: Vec<Occurrence> = line
                .keys
                .iter()
                .map(|key| {
                    let count = seen.entry(key).or_default();
                    let occurrence = if repeats[key] { *count } else { 0 };
                    *count += 1;
                    (key.clone(), occurrence)
                })
                .collect();
            let mut found = rows
                .iter()
                .enumerate()
                .filter(|(_, (known, _))| known.iter().any(|key| keys.contains(key)))
                .map(|(index, _)| index)
                .collect::<Vec<_>>()
                .into_iter();
            let index = found.next().unwrap_or_else(|| {
                let verses = vec![Vec::new(); editions.len()];
                rows.insert(next, (Vec::new(), Row { verses }));
                next
            });
            // This verse joins what was apart until now.
            for (removed, other) in found.enumerate() {
                let (known, row) = rows.remove(other - removed);
                rows[index].0.extend(known);
                for (verses, more) in rows[index].1.verses.iter_mut().zip(row.verses) {
                    verses.extend(more);
                }
            }
            rows[index].0.extend(keys);
            rows[index].1.verses[column].push(line.clone());
            next = index + 1;
        }
    }
    rows.into_iter().map(|(_, row)| row).collect()
}

/// For each key, whether its first, second and later occurrences correspond.
///
/// They do if every edition with the key has it equally often. Otherwise there
/// is no telling which is missing, and [`align`] puts them all in one row.
fn comparable_repeats(editions: &[Vec<Line>]) -> HashMap<&Key, bool> {
    let mut counts: HashMap<&Key, Vec<usize>> = HashMap::new();
    for (column, lines) in editions.iter().enumerate() {
        for key in lines.iter().flat_map(|line| &line.keys) {
            counts.entry(key).or_insert_with(|| vec![0; editions.len()])[column] += 1;
        }
    }
    counts
        .into_iter()
        .map(|(key, counts)| {
            let mut present = counts.into_iter().filter(|count| *count > 0);
            let first = present.next();
            (key, present.all(|count| Some(count) == first))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(label: &str) -> VerseNumber {
        VerseNumber {
            chapter: Label::Number(1, None),
            label: label.parse().unwrap(),
        }
    }

    fn verses(verses: &[(&str, &str)]) -> Vec<Line> {
        verses
            .iter()
            .map(|(label, text)| Line {
                number: number(label),
                keys: vec![Key::Number(
                    Numbering::Shared("n".to_owned()),
                    Book::Genesis,
                    number(label),
                )],
                text: (*text).to_owned(),
            })
            .collect()
    }

    /// Verses with the passages that each contains.
    fn passages(verses: &[(&str, &[&str])]) -> Vec<Line> {
        verses
            .iter()
            .map(|(label, passages)| Line {
                number: number(label),
                keys: passages
                    .iter()
                    .map(|passage| {
                        Key::Passage(PassageId {
                            list: Book::Genesis,
                            locator: passage.parse().unwrap(),
                        })
                    })
                    .collect(),
                text: (*label).to_owned(),
            })
            .collect()
    }

    /// The label of the first edition that has the verse, and every text.
    fn shown(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| {
                let first = row.verses.iter().flatten().next().unwrap();
                let texts: Vec<_> = row.verses.iter().map(|lines| joined(lines)).collect();
                format!("{} {}", first.number.label, texts.join(" "))
            })
            .collect()
    }

    fn joined(lines: &[Line]) -> String {
        let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        if texts.is_empty() {
            "-".to_owned()
        } else {
            texts.join("+")
        }
    }

    #[test]
    fn verses_match_by_passage_whatever_their_number() {
        let hebrew = passages(&[("1", &["1:1"]), ("2", &["1:2"]), ("3", &["1:3"])]);
        let english = passages(&[("title", &["1:1", "1:2"]), ("1", &["1:3"])]);
        assert_eq!(
            shown(&align(&[hebrew.clone(), english.clone()])),
            ["1 1+2 title", "3 3 1"]
        );
        assert_eq!(
            shown(&align(&[english, hebrew])),
            ["title title 1+2", "1 1 3"]
        );
    }

    #[test]
    fn overlapping_divisions_share_a_row() {
        let lead = passages(&[("1", &["1:1", "1:2!a"]), ("2", &["1:2!b"]), ("3", &["1:3"])]);
        let other = passages(&[("1", &["1:1"]), ("2", &["1:2!a", "1:2!b"]), ("3", &["1:3"])]);
        assert_eq!(shown(&align(&[lead, other])), ["1 1+2 1+2", "3 3 3"]);
    }

    #[test]
    fn a_verse_missing_from_either_side_leaves_a_gap() {
        let lead = verses(&[("1", "a"), ("3", "c"), ("4", "d")]);
        let other = verses(&[
            ("title", "T"),
            ("1", "A"),
            ("2", "B"),
            ("3", "C"),
            ("5", "E"),
        ]);
        assert_eq!(
            shown(&align(&[lead, other])),
            ["title - T", "1 a A", "2 - B", "3 c C", "5 - E", "4 d -"]
        );
    }

    #[test]
    fn the_first_edition_sets_the_order() {
        let lead = verses(&[("2", "b"), ("1", "a")]);
        let other = verses(&[("1", "A"), ("2", "B"), ("3", "C")]);
        assert_eq!(shown(&align(&[lead, other])), ["2 b B", "3 - C", "1 a A"]);
    }

    #[test]
    fn repeated_numbers_pair_up_only_when_equally_many() {
        let lead = verses(&[("1", "a"), ("1", "b"), ("2", "c")]);
        let same = verses(&[("1", "A"), ("1", "B"), ("2", "C")]);
        let fewer = verses(&[("1", "AB"), ("2", "C")]);
        assert_eq!(
            shown(&align(&[lead.clone(), same])),
            ["1 a A", "1 b B", "2 c C"]
        );
        assert_eq!(shown(&align(&[lead, fewer])), ["1 a+b AB", "2 c C"]);
    }

    #[test]
    fn editions_without_text_keep_their_place() {
        let lead = verses(&[("1", "a")]);
        assert_eq!(shown(&align(&[vec![], lead])), ["1 - a"]);
        assert_eq!(align(&[]), []);
    }
}
