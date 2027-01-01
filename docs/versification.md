# Versification files

Editions number verses differently, and some have text that others lack. Myriapla
never maps one edition straight to another. Each edition maps its verses to a
shared list of passages, and verses match when they have a passage in common.

Both kinds of file are plain text. `#` starts a comment and blank lines are
ignored. Books are written as USFM codes such as `PSA`.

| File | Contents |
|---|---|
| `versifications/passages/PSA.txt` | The passage list of a book |
| `versifications/king-james/PSA.txt` | A numbering, as named in [`edition.toml`](editions.md) |
| `editions/jps1917/versification/NUM.txt` | One edition's own file, used instead of its numbering's |

The `versifications` folder is beside `editions`, and yours is read after the one
that comes with the program. Passages are named after the Hebrew numbering so far.

## Passage lists

One list per book, naming every passage that any version of the book contains, in a
fixed order:

```
passages EST
A:1-17      # Mordecai's dream, only in the Greek
1:1-22
```

Passage names look like references, but they are only names. They don't have to
agree with any edition.

A passage is the smallest unit that can be matched. If one edition ends a verse
in the middle of another edition's verse, split the passage: `13:6!a, 13:6!b`.

## Versifications

One file per numbering or edition and book, listing verses in the order the edition prints
them:

```
versification king-james
book PSA
passages PSA
51:title covers 51:1-2
51:1-19 = 51:3-21
```

- `verses = passages` pairs them one to one. Both sides must have the same number.
- `verse covers passages` is for one verse that contains several passages.
- `lacks passages` says that the edition doesn't have them.

Every passage in the list must be covered or marked as lacking, so that an
oversight can't pass for a real omission. No verse or passage may appear twice.

A passage from another book's list needs that book's code, as in
`1:1-22 = 2CH 35:1-22` for 1 Esdras. The other list doesn't have to be covered
completely.

## References

| Written | Meaning |
|---|---|
| `51:3` | Chapter 51, verse 3 |
| `77` | A single level, for works cited by saying or section |
| `51:title` | A heading the edition leaves unnumbered |
| `prologue:1` | Text before the first chapter |
| `A:1` | A lettered chapter |
| `2:35a` | A verse whose letter is printed in the edition |
| `13:6!a` | The first part of verse 6 |

Ranges stay within one chapter: `51:3-21`, or `2:35a-o` for printed letters.
Separate several with commas. Numbers go up to 999.
