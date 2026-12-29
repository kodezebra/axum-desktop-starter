#!/usr/bin/env python3
"""Extract structured medicine rows from the Uganda National Drug Register PDF.

The register is an Excel print-out with fixed columns whose wrapped cells
split words mid-token ("DEXAMETHASON E"). Plain text extraction loses the
column boundaries; this parser reads the PDF word boxes from
`pdftotext -bbox-layout` and assigns each word to its column by x position,
then stitches wrapped fragments back together in reading order.

Output is an intermediate JSON (gitignored) consumed by
`scripts/build_uganda_medicines.py` to build the curated reference dataset.

Usage:
    python3 scripts/parse_uganda_ndr.py [path/to/register.pdf] [out.json]
"""

import html
import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_PDF = Path.home() / "Documents/NATIONAL-DRUG-REGISTER-OF-UGANDA-HUMAN-MEDICINES-JUNE-2024.pdf"
DEFAULT_OUT = REPO / "references/curated/uganda-ndr-extracted.json"

# xMin bands from the 792pt-wide landscape letter sheet (verified across pages).
COLUMNS = [
    ("sn", 28, 52),
    ("nda", 52, 112),
    ("holder", 112, 183),
    ("rep", 183, 248),
    ("brand", 248, 312),
    ("generic", 312, 374),
    ("strength", 374, 440),
    ("site", 440, 512),
    ("country", 512, 573),
    ("form", 573, 638),
    ("pack", 638, 706),
    ("date", 706, 760),
]

WORD_RE = re.compile(
    r'<word xMin="([\d.]+)" yMin="([\d.]+)" xMax="([\d.]+)" yMax="([\d.]+)">([^<]*)</word>'
)
PAGE_RE = re.compile(r"<page[^>]*>(.*?)</page>", re.S)
LINE_RE = re.compile(r"<line[^>]*>(.*?)</line>", re.S)
NOISE_RE = re.compile(
    r"^(NATIONAL|DRUG|REGISTER|OF|UGANDA|-|HUMAN|MEDICINES|JUNE|2024|Page|of|"
    r"S/N|NDA|REGISTRATION|NUMBER|LOCAL|TECHNICAL|REPRESENTATIVE|NAME|GENERIC|"
    r"STRENGTH|MANUFACTURING|SITE|COUNTRY|MANUFACTURE|DOSAGE|FORM|PACK|SIZE|DATE|"
    r"LICENSE|HOLDER)$"
)
# Numeric fragments matter in strength/pack/date and in wrapped NDA numbers,
# but are stray column overflow in name/generic/manufacturer fields.
NUMERIC_KEEP = {"nda", "strength", "pack", "date"}


def column_for(x: float) -> str | None:
    for name, lo, hi in COLUMNS:
        if lo <= x < hi:
            return name
    return None


def parse_bbox(text: str) -> list[dict]:
    """Return one dict per S/N-delimited record."""
    records: list[dict] = []
    for page in PAGE_RE.findall(text):
        words: list[tuple[float, float, str]] = []
        for line in LINE_RE.findall(page):
            for x, y, _x2, _y2, word in WORD_RE.findall(line):
                words.append((float(y), float(x), html.unescape(word)))
        # Group into visual rows by y; pdftotext emits words column-by-column.
        rows: list[tuple[float, list[tuple[float, str]]]] = []
        for y, x, word in sorted(words):
            if rows and abs(rows[-1][0] - y) < 3.0:
                rows[-1][1].append((x, word))
            else:
                rows.append((y, [(x, word)]))
        # S/N is printed *below* its record (Excel puts the row label at
        # the bottom of the wrapped cell). Content for S/N row k therefore
        # spans from the previous S/N row (or page header) up to row k.
        header_end = -1
        for i, (_y, ws) in enumerate(rows):
            if any(52 <= x < 112 and w == "NUMBER" for x, w in ws):
                header_end = i
        sn_rows = [
            (i, w)
            for i, (_y, ws) in enumerate(rows)
            for x, w in ws
            if 28 <= x < 52 and re.fullmatch(r"\d{1,5}", w)
        ]
        for k, (end, sn) in enumerate(sn_rows):
            start = header_end + 1 if k == 0 else sn_rows[k - 1][0] + 1
            cells: dict[str, list[tuple[float, float, str]]] = defaultdict(list)
            for y, ws in rows[start : end + 1]:
                if y > 570:  # "Page X of 1405" footer
                    continue
                for x, word in ws:
                    col = column_for(x)
                    if col and col != "sn":
                        cells[col].append((y, x, word))
            record: dict[str, str] = {"sn": sn}
            for name, *_ in COLUMNS:
                if name == "sn":
                    continue
                parts = [
                    w
                    for _y, _x, w in sorted(cells[name])
                    if not NOISE_RE.fullmatch(w)
                    and (name in NUMERIC_KEEP or not re.fullmatch(r"\d{1,5}", w))
                ]
                joined = join_fragments(" ".join(parts))
                if name == "nda":
                    joined = joined.replace(" ", "")
                record[name] = joined
            records.append(record)
    return records


def join_fragments(text: str) -> str:
    """Repair Excel wrap splits like 'CETIRIZINE DIHYDROCHLORID E'."""
    words = text.split()
    out: list[str] = []
    for word in words:
        if out and len(word) == 1 and word.isalpha() and len(out[-1]) >= 4 and out[-1].isalpha():
            out[-1] += word
        elif out and len(out[-1]) == 1 and out[-1].isalpha() and len(word) >= 4 and word.isalpha():
            out[-1] = out[-1] + word
        else:
            out.append(word)
    return " ".join(out).strip()


def main() -> None:
    pdf = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_PDF
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else DEFAULT_OUT
    if not pdf.exists():
        raise SystemExit(f"PDF not found: {pdf}")
    proc = subprocess.run(
        ["pdftotext", "-bbox-layout", str(pdf), "-"],
        capture_output=True,
        check=True,
    )
    records = parse_bbox(proc.stdout.decode("utf-8", errors="replace"))
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(records, indent=1, ensure_ascii=False) + "\n")
    print(f"Parsed {len(records)} records -> {out}")
    with_generic = sum(1 for r in records if r["generic"])
    with_brand = sum(1 for r in records if r["brand"])
    with_strength = sum(1 for r in records if r["strength"])
    print(f"generic={with_generic} brand={with_brand} strength={with_strength}")


if __name__ == "__main__":
    main()
