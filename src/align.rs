//! Lines up the verses of editions that share a numbering.

use crate::library::Verse;
use crate::reference::Label;
use std::collections::HashMap;

/// One verse across several editions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: Label,
    /// A text for each edition, in the order given to [`align`]. `None` if the
    /// edition lacks the verse.
    pub texts: Vec<Option<String>>,
}

/// Rows follow the first edition. A verse it lacks comes immediately after the
/// verse that precedes it in the edition that has it, without sorting by label.
#[must_use]
pub fn align(editions: &[&[Verse]]) -> Vec<Row> {
    let mut rows: Vec<(Label, usize, Vec<Option<String>>)> = Vec::new();
    let repeats = comparable_repeats(editions);
    for (column, verses) in editions.iter().enumerate() {
        let mut seen: HashMap<Label, usize> = HashMap::new();
        let mut next = 0;
        for verse in *verses {
            let count = seen.entry(verse.label).or_default();
            let occurrence = if repeats[&verse.label] { *count } else { 0 };
            *count += 1;
            let found = rows
                .iter()
                .position(|(label, nth, _)| (*label, *nth) == (verse.label, occurrence));
            let index = found.unwrap_or_else(|| {
                rows.insert(next, (verse.label, occurrence, vec![None; editions.len()]));
                next
            });
            match &mut rows[index].2[column] {
                Some(text) => {
                    text.push('\n');
                    text.push_str(&verse.text);
                }
                empty => *empty = Some(verse.text.clone()),
            }
            next = index + 1;
        }
    }
    rows.into_iter()
        .map(|(label, _, texts)| Row { label, texts })
        .collect()
}

/// For each label, whether its first, second and later occurrences correspond.
///
/// They do if every edition with the label has it equally often. Otherwise there
/// is no telling which is missing, and [`align`] puts them all in one row.
fn comparable_repeats(editions: &[&[Verse]]) -> HashMap<Label, bool> {
    let mut counts: HashMap<Label, Vec<usize>> = HashMap::new();
    for (column, verses) in editions.iter().enumerate() {
        for verse in *verses {
            counts
                .entry(verse.label)
                .or_insert_with(|| vec![0; editions.len()])[column] += 1;
        }
    }
    counts
        .into_iter()
        .map(|(label, counts)| {
            let mut present = counts.into_iter().filter(|count| *count > 0);
            let first = present.next();
            (label, present.all(|count| Some(count) == first))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verses(verses: &[(&str, &str)]) -> Vec<Verse> {
        verses
            .iter()
            .map(|(label, text)| Verse {
                label: label.parse().unwrap(),
                text: (*text).to_owned(),
            })
            .collect()
    }

    fn shown(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| {
                let texts: Vec<_> = row
                    .texts
                    .iter()
                    .map(|text| text.as_deref().unwrap_or("-"))
                    .collect();
                format!("{} {}", row.label, texts.join(" "))
            })
            .collect()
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
            shown(&align(&[&lead, &other])),
            ["title - T", "1 a A", "2 - B", "3 c C", "5 - E", "4 d -"]
        );
    }

    #[test]
    fn the_first_edition_sets_the_order() {
        let lead = verses(&[("2", "b"), ("1", "a")]);
        let other = verses(&[("1", "A"), ("2", "B"), ("3", "C")]);
        assert_eq!(shown(&align(&[&lead, &other])), ["2 b B", "3 - C", "1 a A"]);
    }

    #[test]
    fn repeated_numbers_pair_up_only_when_equally_many() {
        let lead = verses(&[("1", "a"), ("1", "b"), ("2", "c")]);
        let same = verses(&[("1", "A"), ("1", "B"), ("2", "C")]);
        let fewer = verses(&[("1", "AB"), ("2", "C")]);
        assert_eq!(shown(&align(&[&lead, &same])), ["1 a A", "1 b B", "2 c C"]);
        assert_eq!(shown(&align(&[&lead, &fewer])), ["1 a\nb AB", "2 c C"]);
    }

    #[test]
    fn editions_without_text_keep_their_place() {
        let lead = verses(&[("1", "a")]);
        assert_eq!(shown(&align(&[&[], &lead])), ["1 - a"]);
        assert_eq!(align(&[]), []);
    }
}
