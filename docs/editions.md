# Editions

Myriapla reads its editions from folders when it starts. It looks in two places:

- the `editions` folder that comes with the program, which is `data/editions` in
  this repository
- your own, which is `~/.local/share/myriapla/editions` on Linux,
  `~/Library/Application Support/Myriapla/editions` on macOS and
  `%APPDATA%\Myriapla\data\editions` on Windows

Each folder inside is one edition, and the folder's name is the edition's id. An
edition of your own replaces one that comes with the program if the ids are the same.

## `edition.toml`

```toml
name = "Byzantine Greek New Testament"
short-name = "Byzantine"
language = "grc"
licence = "Public domain"
numbering = "king-james"
own-chapters = ["JHN 1", "2CO 13"]

[source]
service = "free-use-bible"
id = "grc_byz"
```

| Key | Meaning |
|---|---|
| `name` | The full name |
| `short-name` | Shown where space is short. The same as `name` if left out |
| `language` | A language tag such as `en`, `grc` or `hbo` |
| `licence` | The licence of the text |
| `numbering` | Editions with the same numbering are lined up verse by verse. An edition without one is shown by itself |
| `own-chapters` | Chapters, by USFM book code, where verse numbers mean something else than in the rest of the numbering. These are shown by themselves |
| `source` | The online service that has the text. Left out if the text is in the folder |

The numberings in use are `hebrew` for Sefaria's texts of the Tanakh, `king-james`
and `brenton`. Any other name can be used too.

### Services

[Sefaria](https://www.sefaria.org):

```toml
[source]
service = "sefaria"
version = "The Koren Jerusalem Bible"
language = "english"
```

`version` and `language` are the `versionTitle` and `languageFamilyName` in
Sefaria's list of versions, such as
<https://www.sefaria.org/api/texts/versions/Genesis>. Only the books of the Tanakh
are read.

[Free Use Bible API](https://bible.helloao.org):

```toml
[source]
service = "free-use-bible"
id = "BSB"
separate-psalm-titles = true
```

`id` is from <https://bible.helloao.org/api/available_translations.json>.
`separate-psalm-titles` is for editions whose psalm titles the service puts at the
start of verse 1.

## Text files

There is one file per book, named after its USFM code: `GEN.txt`, `PSA.txt`. Each
line has a reference, a tab and the text of the verse:

```
PSA 51:title	To the chief Musician
PSA 51:1	Have mercy upon me, O God
```

Verses are shown in the order of the file. Besides numbers there are lettered
verses (`1KI 12:24a`), lettered chapters (`ESG A:1`) and prologues
(`SIR prologue:1`). Psalm 151 can be a chapter of Psalms (`PSA 151:1`) or a file of
its own (`PS2 1:1`). Either way, the arrangement of books decides whether it is shown as
the last psalm. The files are UTF-8.
