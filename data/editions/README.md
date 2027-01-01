# Included editions

One folder per edition. `docs/editions.md` explains the files in them. Editions
without text files are read from an online service.

`tools/convert_texts.py` makes the text files from the sources below.

| Folder | Text | Source | Licence |
|---|---|---|---|
| `leningrad` | Leningrad Codex | [Open Scriptures Hebrew Bible](https://github.com/openscriptures/morphhb), commit `db6c5c9` | Public domain |
| `swete`, `swete-second` | *The Old Testament in Greek*, ed. H. B. Swete | [LXX-Swete-1930](https://github.com/eliranwong/LXX-Swete-1930), commit `1d3efc3`, compiled by Pasquale Amicarelli and Eliran Wong | [GPLv3](swete/LICENSE) |
| `sblgnt` | SBL Greek New Testament | [LogosBible/SBLGNT](https://github.com/LogosBible/SBLGNT), commit `489e959` | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| `kjv` | King James Version, 1769 text, with Apocrypha | [eBible.org](https://ebible.org/details.php?id=eng-kjv), file of 2026-12-25 | Public domain, except for printing in the UK |
| `jps1917` | *The Holy Scriptures*, Jewish Publication Society, 1917 | [eBible.org](https://ebible.org/details.php?id=engjps), file of 2026-12-25 | Public domain |

The SBL Greek New Testament is copyright 2010 by the Society of Biblical Literature
and Logos Bible Software.

## Changes

- **Leningrad Codex:** word analysis, notes and the paragraph marks פ and ס are left
  out. Where the written and read forms differ, the written form is in `()` and is
  followed by the read form in `[]`.
- **Swete:** the lettered verses, which the source codes as `[1]`, `[2]`, have their
  letters back, as in 3 Kingdoms 12:24a. The additions to Esther are chapters A to F.
  Apparatus marks are left out. `swete-second` has the books printed in a second text:
  Codex Sinaiticus for Tobit, and the Old Greek for Daniel, Susanna and Bel. The
  Psalms of Solomon, Odes and 1 Enoch aren't included yet.
- **SBL Greek New Testament:** apparatus marks are left out.
- **KJV:** Strong's numbers, footnotes, section headings, the notes after the letters
  and the marking of added words are left out. Psalm headings are `title`.
- **JPS 1917:** the source follows English numbering and gives the printed edition's
  Hebrew numbers in brackets. The Hebrew numbers are restored, including in Psalm 70,
  where the source omits them. Errors listed in `tools/jps1917-corrections.tsv`
  are corrected.

Swete's text lacks many verses that other editions have. Their numbers are missing
here too.

## Checks

The Leningrad Codex and JPS 1917 were compared verse by verse with
[Sefaria](https://www.sefaria.org)'s copies, and JPS 1917 also with
[Wikisource](https://en.wikisource.org/wiki/Bible_(Jewish_Publication_Society_1917)).

- Sefaria numbers the Ten Commandments differently from the Leningrad Codex in Exodus
  20 and Deuteronomy 5, and prints Numbers 25:19 as part of 26:1.
- Malachi 3:16 has את where Sefaria has אל, and the written form in Ezekiel 4:6
  differs by one letter.
- Nehemiah 7 has 73 verses in JPS 1917 and 72 in the Leningrad Codex, which lacks the
  verse about horses and mules.
