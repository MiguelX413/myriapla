#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Convert the published sources of the included texts to data/editions.

Usage: uv run --script tools/convert_texts.py DOWNLOADS OUTPUT

DOWNLOADS holds the archives listed in SOURCES. Each is checked against its
SHA-256 first, so the same archives always give the same output. See
data/editions/README.md for where they come from and what is changed.
"""

import hashlib
import io
import re
import sys
import tarfile
import unicodedata
import xml.etree.ElementTree as ElementTree
import zipfile
from collections import defaultdict
from collections.abc import Iterator
from dataclasses import dataclass, field
from itertools import pairwise
from pathlib import Path

SOURCES = {
    "wlc.tgz": "e1d35063a29bbfa393f33c9b71dce72ad30b58539d3ac3ef37c756354f818242",
    "sblgnt.tgz": "e8694215321f93a5ecded9376bbabd97dff137ac4b12d83047bc2a78d85c07a5",
    "swete.tgz": "41574db5b44390680bbc433b95acec74f381731fcb5ca51f9abc49d89f3e55d5",
    "jps.zip": "7bcd941a95574959fd961e2455927dd071323097a6d277979d68c6c100005112",
    "kjv.zip": "c79e6b124e97010e0019f82f22cbf3e671861adf35c7d604b249934162cf1935",
}

HEBREW_BOOKS = {
    "Gen": "GEN",
    "Exod": "EXO",
    "Lev": "LEV",
    "Num": "NUM",
    "Deut": "DEU",
    "Josh": "JOS",
    "Judg": "JDG",
    "Ruth": "RUT",
    "Isa": "ISA",
    "Jer": "JER",
    "Ezek": "EZK",
    "Hos": "HOS",
    "Joel": "JOL",
    "Amos": "AMO",
    "Obad": "OBA",
    "Jonah": "JON",
    "Mic": "MIC",
    "Nah": "NAM",
    "Hab": "HAB",
    "Zeph": "ZEP",
    "Hag": "HAG",
    "Zech": "ZEC",
    "Mal": "MAL",
    "Ps": "PSA",
    "Prov": "PRO",
    "Job": "JOB",
    "Song": "SNG",
    "Lam": "LAM",
    "Eccl": "ECC",
    "Esth": "EST",
    "Dan": "DAN",
    "Ezra": "EZR",
    "Neh": "NEH",
    "1Sam": "1SA",
    "2Sam": "2SA",
    "1Kgs": "1KI",
    "2Kgs": "2KI",
    "1Chr": "1CH",
    "2Chr": "2CH",
}
GREEK_BOOKS = {
    "Matt": "MAT",
    "Mark": "MRK",
    "Luke": "LUK",
    "John": "JHN",
    "Acts": "ACT",
    "Rom": "ROM",
    "Gal": "GAL",
    "Eph": "EPH",
    "Phil": "PHP",
    "Col": "COL",
    "Titus": "TIT",
    "Phlm": "PHM",
    "Heb": "HEB",
    "Jas": "JAS",
    "Jude": "JUD",
    "Rev": "REV",
    "1Cor": "1CO",
    "2Cor": "2CO",
    "1Thess": "1TH",
    "2Thess": "2TH",
    "1Tim": "1TI",
    "2Tim": "2TI",
    "1Pet": "1PE",
    "2Pet": "2PE",
    "1John": "1JN",
    "2John": "2JN",
    "3John": "3JN",
}
SWETE_BOOKS = {
    "Gen": "GEN",
    "Exo": "EXO",
    "Lev": "LEV",
    "Num": "NUM",
    "Deu": "DEU",
    "Jos": "JOS",
    "Jdg": "JDG",
    "Rut": "RUT",
    "Ezr": "EZR",
    "Neh": "NEH",
    "Psa": "PSA",
    "Pro": "PRO",
    "Ecc": "ECC",
    "Sol": "SNG",
    "Job": "JOB",
    "Wis": "WIS",
    "Sir": "SIR",
    "Est": "ESG",
    "Jdt": "JDT",
    "Tob": "TOB",
    "Hos": "HOS",
    "Amo": "AMO",
    "Mic": "MIC",
    "Joe": "JOL",
    "Oba": "OBA",
    "Jon": "JON",
    "Nah": "NAM",
    "Hab": "HAB",
    "Zep": "ZEP",
    "Hag": "HAG",
    "Zec": "ZEC",
    "Mal": "MAL",
    "Isa": "ISA",
    "Jer": "JER",
    "Bar": "BAR",
    "Lam": "LAM",
    "Epj": "LJE",
    "Eze": "EZK",
    "Dat": "DAG",
    "Sut": "SUS",
    "Bet": "BEL",
    "1Sa": "1SA",
    "2Sa": "2SA",
    "1Ki": "1KI",
    "2Ki": "2KI",
    "1Ch": "1CH",
    "2Ch": "2CH",
    "1Es": "1ES",
    "1Ma": "1MA",
    "2Ma": "2MA",
    "3Ma": "3MA",
    "4Ma": "4MA",
}
# Books that Swete prints in a second text: Codex Sinaiticus for Tobit, and the Old
# Greek beside Theodotion for Daniel.
SWETE_SECOND_BOOKS = {
    "Tbs": "TOB",
    "Dan": "DAG",
    "Sus": "SUS",
    "Bel": "BEL",
}
# Not in the program's list of books yet.
SWETE_OMITTED = {"Pss", "Ode", "1En"}


@dataclass
class Edition:
    name: str
    # The text of each verse, by book and then by reference.
    books: dict[str, dict[str, str]] = field(default_factory=dict)

    def add(self, book: str, locator: str, text: str) -> None:
        text = " ".join(text.split())
        where = f"{self.name} {book} {locator}"
        if not text:
            raise ValueError(f"{where}: no text")
        verses = self.books.setdefault(book, {})
        if locator in verses:
            raise ValueError(f"{where}: appears twice")
        verses[locator] = text

    def write(self, output: Path) -> None:
        directory = output / self.name
        directory.mkdir(parents=True, exist_ok=True)
        for book, verses in self.books.items():
            lines = (f"{book} {locator}\t{text}\n" for locator, text in verses.items())
            (directory / f"{book}.txt").write_text(
                "".join(lines), encoding="utf-8", newline="\n"
            )


def read_archive(data: bytes, pattern: str) -> Iterator[tuple[str, str]]:
    """Yield the name and content of each matching file, without extracting any."""
    if data[:2] == b"PK":
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for name in sorted(archive.namelist()):
                if re.search(pattern, name):
                    yield name, archive.read(name).decode("utf-8-sig")
    else:
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            for member in sorted(archive.getmembers(), key=lambda member: member.name):
                file = archive.extractfile(member)
                # None for directories.
                if file and re.search(pattern, member.name):
                    yield member.name, file.read().decode("utf-8-sig")


def leningrad(data: bytes) -> Edition:
    edition = Edition("leningrad")
    for _, content in read_archive(data, r"/wlc/(?!VerseMap)\w+\.xml$"):
        for verse in ElementTree.fromstring(content).iter():
            if verse.tag.endswith("}verse"):
                source, chapter, number = verse.attrib["osisID"].split(".")
                edition.add(
                    HEBREW_BOOKS[source], f"{chapter}:{number}", hebrew_verse(verse)
                )
    return edition


def hebrew_verse(verse: ElementTree.Element) -> str:
    """Written forms go in (), and what is read instead in []."""
    parts = []
    for element in verse:
        tag, kind = element.tag.rpartition("}")[2], element.get("type")
        if tag == "w":
            word = "".join(element.itertext())
            parts.append(f"({word})" if kind == "x-ketiv" else word)
        elif tag == "note" and kind == "variant":
            for reading in element:
                if reading.get("type") == "x-qere":
                    words = "".join(reading.itertext()).split()
                    parts.append(f" [{' '.join(words)}] ")
        elif tag == "seg" and kind not in ("x-pe", "x-samekh"):
            parts.append("".join(element.itertext()))
        parts.append(element.tail or "")
    # The source marks the joins between parts of a word with slashes.
    return "".join(parts).replace("/", "")


def sblgnt(data: bytes) -> Edition:
    edition = Edition("sblgnt")
    # Digits number repeated marks within a verse.
    apparatus = dict.fromkeys(map(ord, "⸀⸁⸂⸃⸄⸅0123456789"))
    for _, content in read_archive(data, r"/data/sblgnt/text/\w+\.txt$"):
        for line in content.splitlines():
            reference, tab, text = line.partition("\t")
            if not tab:
                continue
            source, locator = reference.split(" ")
            text = unicodedata.normalize("NFC", text.translate(apparatus))
            edition.add(GREEK_BOOKS[source], locator, text)
    return edition


def swete(data: bytes) -> tuple[Edition, Edition]:
    files = dict(read_archive(data, r"/0[01]-Swete_\w+\.csv$"))
    words, verses = (
        [line.split("\t") for line in files[name].splitlines()]
        for name in sorted(files, reverse=True)
    )
    if [int(number) for number, _ in words] != list(range(1, len(words) + 1)):
        raise ValueError("swete: word numbers are not consecutive")
    first, second = Edition("swete"), Edition("swete-second")
    starts = [int(start) - 1 for start, _ in verses] + [len(words)]
    for (_, reference), (start, end) in zip(verses, pairwise(starts), strict=True):
        source, locator = reference.split(".")
        text = " ".join(word for _, word in words[start:end])
        text = unicodedata.normalize("NFC", text.replace("⸆", ""))
        if source in SWETE_OMITTED:
            continue
        if not text.strip("⸂⸃ "):
            # Only a mark in the source: Swete's text doesn't have this verse.
            print("swete: no text for", reference)
            continue
        if source == "Sip":
            first.add("SIR", f"prologue:{locator.partition(':')[2]}", text)
        elif source == "Est":
            for label, portion in esther(locator, text):
                first.add("ESG", label, portion)
        else:
            edition = second if source in SWETE_SECOND_BOOKS else first
            book = SWETE_SECOND_BOOKS.get(source) or SWETE_BOOKS[source]
            for label, portion in lettered(source, locator, text):
                edition.add(book, label, portion)
    return first, second


def lettered(source: str, locator: str, text: str) -> Iterator[tuple[str, str]]:
    """Split off the verses that Swete prints with letters, coded [1], [2]..."""
    text = re.sub("[⸂⸃]", "", text)
    if (source, locator) in (("2Sa", "23:30"), ("Sir", "30:24")):
        # An alternative number that Swete prints inside the verse, not a letter.
        text = re.sub(r"\[\d+\]", "", text)
    pieces = re.split(r"\[(\d+)\]", text)
    yield locator, pieces[0]
    for number, portion in zip(map(int, pieces[1::2]), pieces[2::2], strict=True):
        yield f"{locator}{chr(ord('a') + number - 1)}", portion


ADDITIONS = {
    "1:1": "A",
    "3:13": "B",
    "4:17": "C",
    "5:1": "D",
    "5:2": "D",
    "8:12": "E",
    "10:3": "F",
}


def esther(locator: str, text: str) -> Iterator[tuple[str, str]]:
    """Give the six additions Swete's lettered chapters. ⸂ ⸃ enclose each one."""
    if locator not in ADDITIONS:
        yield locator, text
        return
    chapter = ADDITIONS[locator]
    pieces = re.split(r"\[(\d+)\]", re.sub("[⸂⸃]", "", text))
    if pieces[0].strip():
        yield locator, pieces[0]
    for number, portion in zip(pieces[1::2], pieces[2::2], strict=True):
        # Swete counts the verse after Addition A as 18, which is also his 1:1.
        yield (
            ("1:1" if (chapter, number) == ("A", "18") else f"{chapter}:{number}"),
            portion,
        )


def usfm_book(content: str) -> str:
    match = re.match(r"\\id (\w+)", content)
    if not match:
        raise ValueError(f"no book code: {content[:60]!r}")
    return match[1]


def usfm_verses(content: str) -> Iterator[tuple[str, str]]:
    """Yield (locator, text) from the small part of USFM the two sources use."""
    content = re.sub(r"\\f .*?\\f\*", "", content, flags=re.S)
    content = re.sub(r"\\s1[^\n]*|\\ms1[^\n]*|\\b\b", "", content)
    content = re.sub(r"\|[^\\\n]*(?=\\\+?w\*)", "", content)
    # A closing marker ends at its asterisk, so the space after it is text.
    content = re.sub(r"\\\+?(?:w|add|nd|wj)(?:\*| )", "", content)
    chapter = None
    for match in re.finditer(r"\\(\w+)([^\\]*)", content):
        marker, text = match[1], match[2].strip()
        if marker == "c":
            chapter, label, started = text, None, False
        elif chapter is None:
            continue
        elif marker == "v":
            label, _, text = text.partition(" ")
            started = True
            yield f"{chapter}:{label}", text
        elif marker == "d":
            if started:
                raise ValueError(f"heading after verse {chapter}:{label}")
            yield f"{chapter}:title", text
        elif marker in ("p", "q1"):
            if text:
                yield (
                    (f"{chapter}:{label}" if started else f"{chapter}:unnumbered"),
                    text,
                )
        else:
            raise ValueError(f"unexpected marker {marker} in chapter {chapter}")


def kjv(data: bytes) -> Edition:
    edition = Edition("kjv")
    for _, content in read_archive(data, r"(?<!FRT)eng-kjv\.usfm$"):
        book = usfm_book(content)
        gathered = defaultdict[str, list[str]](list)
        paragraphs = 0
        for locator, text in usfm_verses(content):
            if locator.endswith(":unnumbered"):
                if book != "SIR":
                    raise ValueError(f"kjv {book} {locator}: {text[:60]}")
                paragraphs += 1
                locator = f"prologue:{paragraphs}"
            gathered[locator].append(text)
        for locator, texts in gathered.items():
            edition.add(book, locator, " ".join(texts).replace("¶", ""))
    return edition


def jps(data: bytes) -> Edition:
    """Restore the printed edition's Hebrew numbering, given as (51-3)."""
    edition = Edition("jps1917")
    for _, content in read_archive(data, r"engjps\.usfm$"):
        book = usfm_book(content)
        gathered = defaultdict[str, list[str]](list)
        for locator, text in usfm_verses(content):
            if book == "PSA":
                text = re.sub(r"^BOOK [IV]+ ", "", text)
            pieces = re.split(r"\((\d+)-(\d+)\)", text)
            if pieces[0].strip():
                gathered[locator].append(pieces[0])
            for chapter, verse, portion in zip(
                pieces[1::3], pieces[2::3], pieces[3::3], strict=True
            ):
                gathered[f"{chapter}:{verse}"].append(portion)
        for locator, texts in gathered.items():
            edition.add(book, locator, " ".join(texts))
    renumber_psalm_70(edition.books["PSA"])
    return edition


def renumber_psalm_70(psalms: dict[str, str]) -> None:
    """Number the heading, as the printed edition does. The source omits this."""
    verses = [psalms[f"70:{number}"] for number in range(1, 6)]
    heading, memorial, first = verses[0].partition("to make memorial.")
    if not first or "70:6" in psalms:
        raise ValueError("jps1917 PSA 70: not numbered as expected")
    renumbered = [heading + memorial, first.strip(), *verses[1:]]
    # Rebuilt in order, because the order of verses is the order of the file.
    entries = []
    for locator, text in psalms.items():
        if locator == "70:1":
            entries += [
                (f"70:{number}", text) for number, text in enumerate(renumbered, 1)
            ]
        elif not locator.startswith("70:"):
            entries.append((locator, text))
    psalms.clear()
    psalms.update(entries)


def correct(edition: Edition, path: Path) -> None:
    """Apply a list of corrections: reference, wrong text and right text per line.

    The wrong text must occur exactly once in the verse, so a correction can't go
    stale unnoticed when a source changes.
    """
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        reference, wrong, right = line.split("\t")
        book, locator = reference.split(" ")
        text = edition.books[book][locator]
        if text.count(wrong) != 1:
            raise ValueError(f"{edition.name} {reference}: expected {wrong!r} once")
        edition.books[book][locator] = text.replace(wrong, right)


def main() -> None:
    downloads, output = map(Path, sys.argv[1:])
    data = {}
    for name, expected in SOURCES.items():
        data[name] = (downloads / name).read_bytes()
        found = hashlib.sha256(data[name]).hexdigest()
        if found != expected:
            sys.exit(f"{name}: expected SHA-256 {expected}, found {found}")
    editions = [
        leningrad(data["wlc.tgz"]),
        *swete(data["swete.tgz"]),
        sblgnt(data["sblgnt.tgz"]),
        kjv(data["kjv.zip"]),
        jps(data["jps.zip"]),
    ]
    correct(editions[-1], Path(__file__).with_name("jps1917-corrections.tsv"))
    for edition in editions:
        edition.write(output)
        print(
            edition.name,
            len(edition.books),
            "books",
            sum(map(len, edition.books.values())),
            "verses",
        )


if __name__ == "__main__":
    main()
