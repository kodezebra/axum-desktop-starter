#!/usr/bin/env python3
"""Convert a LOINC release into a Dr Oryx reference dataset (JSON).

Usage:
    python3 scripts/loinc_to_dataset.py <loinc_dir_or_zip_or_Loinc.csv> <out.json> \
        [--version 2.80] [--limit N]

Reads Loinc.csv (required) and PanelsAndForms.csv (optional) from a
directory, a release zip, or a single Loinc.csv path, then emits the
manifest accepted by the Reference Library's "Import dataset" button
(POST /api/v1/references/import).

Only active LOINC terms are emitted. Panel membership and EXAMPLE_UNITS
are carried over; reference ranges are not part of LOINC core and stay a
facility concern. Use --codes/--codes-from-local to keep only the terms
you need instead of the full release.
"""

import argparse
import csv
import io
import json
import os
import re
import sys
import zipfile


class Release:
    """Reads named CSV members from a directory, zip, or single file."""

    def __init__(self, path: str):
        self.path = path
        self.zip = zipfile.ZipFile(path) if zipfile.is_zipfile(path) else None

    def names(self) -> list[str]:
        if self.zip:
            return self.zip.namelist()
        if os.path.isdir(self.path):
            return os.listdir(self.path)
        return [os.path.basename(self.path)]

    def open(self, wanted: str):
        for name in self.names():
            base = name.rsplit("/", 1)[-1]
            if base.lower() != wanted.lower():
                continue
            if self.zip:
                return io.TextIOWrapper(
                    self.zip.open(name), encoding="utf-8-sig", errors="replace"
                )
            if os.path.isdir(self.path):
                return open(os.path.join(self.path, name), encoding="utf-8-sig", errors="replace")
            return open(self.path, encoding="utf-8-sig", errors="replace")
        return None


def rows(release: Release, name: str) -> list[dict]:
    handle = release.open(name)
    if handle is None:
        return []
    with handle:
        return list(csv.DictReader(handle))


def value_type(scale: str) -> str:
    return {
        "qn": "NUMERIC",
        "ord": "CODED",
        "ordqn": "CODED",
        "ql": "CODED",
        "nom": "CODED",
        "doc": "TEXT",
        "semqn": "TEXT",
    }.get((scale or "").strip().lower(), "TEXT")


def first_unit(raw: str) -> str:
    # LOINC separates alternative example units with ';' (never '/',
    # which is part of UCUM expressions like g/dL).
    return re.split(r";", raw or "")[0].strip()


def terms(raw: str) -> list[str]:
    return [t.strip() for t in re.split(r"[;|]", raw or "") if t.strip()]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", help="LOINC directory, release zip, or Loinc.csv")
    parser.add_argument("output", help="dataset JSON to write")
    parser.add_argument("--version", default="unknown", help="LOINC release, e.g. 2.80")
    parser.add_argument("--limit", type=int, default=0, help="only N terms (smoke tests)")
    parser.add_argument(
        "--codes",
        default="",
        help="comma-separated LOINC codes to keep (others are dropped)",
    )
    parser.add_argument(
        "--codes-from-local",
        default="",
        help="app.sqlite path: keep the LOINC codes already on local lab tests",
    )
    parser.add_argument(
        "--extras",
        default="",
        help="optional JSON with illustrative reference intervals and UCUM unitConversions",
    )
    args = parser.parse_args()

    wanted: set[str] = {c.strip() for c in args.codes.split(",") if c.strip()}
    if args.codes_from_local:
        import sqlite3

        conn = sqlite3.connect(f"file:{args.codes_from_local}?mode=ro", uri=True)
        try:
            for (code,) in conn.execute(
                "SELECT DISTINCT loinc_code FROM lab_tests "
                "WHERE loinc_code IS NOT NULL AND trim(loinc_code) != ''"
            ):
                wanted.add(code.strip())
        finally:
            conn.close()
        if not wanted:
            print(
                "warning: no LOINC codes on local lab tests; importing all terms",
                file=sys.stderr,
            )

    release = Release(args.source)
    loinc_rows = rows(release, "Loinc.csv")
    if not loinc_rows:
        print(f"error: no Loinc.csv found in {args.source}", file=sys.stderr)
        return 1

    panels: dict[str, list[str]] = {}
    for row in rows(release, "PanelsAndForms.csv"):
        # LOINC 2.81+ renamed the panel columns (ParentLoinc/Loinc);
        # older releases used PARENT_LOINC/CHILD_LOINC.
        parent = (row.get("ParentLoinc") or row.get("PARENT_LOINC") or "").strip()
        child = (row.get("Loinc") or row.get("CHILD_LOINC") or "").strip()
        if parent and child and parent != child:
            siblings = panels.setdefault(parent, [])
            if child not in siblings:
                siblings.append(child)

    tests: list[dict] = []
    units: dict[str, str] = {}
    for row in loinc_rows:
        code = (row.get("LOINC_NUM") or "").strip()
        if not code:
            continue
        if wanted and code not in wanted:
            continue
        status = (row.get("STATUS") or "").strip().upper()
        if status and status != "ACTIVE":
            continue
        component = (row.get("COMPONENT") or "").strip()
        system = (row.get("SYSTEM") or "").strip()
        long_name = (row.get("LONG_COMMON_NAME") or "").strip()
        display = long_name or " ".join(p for p in [component, system] if p) or code
        unit = first_unit(row.get("EXAMPLE_UNITS") or "")
        if unit:
            units.setdefault(unit, unit)
        synonyms = []
        for raw in (
            row.get("SHORTNAME") or "",
            row.get("COMPONENT") or "",
            row.get("RELATEDNAMES2") or "",
        ):
            for term in terms(raw):
                if term.lower() != display.lower() and term not in synonyms:
                    synonyms.append(term)
        record = {
            "id": f"loinc:{code}",
            "loincCode": code,
            "displayName": display,
            "category": (row.get("CLASS") or "Other").strip() or "Other",
            "specimenType": system or "Other",
            "valueType": value_type(row.get("SCALE_TYP") or ""),
            "synonyms": synonyms,
        }
        if unit:
            record["defaultUnit"] = unit
        if panels.get(code):
            record["isPanel"] = True
            record["components"] = [f"loinc:{c}" for c in panels[code]]
        tests.append(record)
        if args.limit and len(tests) >= args.limit:
            break

    # A filtered import keeps panel components only when the component
    # itself is kept, otherwise the manifest would reference a missing term.
    kept_codes = {t["loincCode"] for t in tests}
    for test in tests:
        if "components" in test:
            test["components"] = [
                c for c in test["components"] if c.split(":", 1)[1] in kept_codes
            ]
            if not test["components"]:
                test.pop("components")
                test.pop("isPanel", None)

    extras = {}
    if args.extras:
        with open(args.extras, encoding="utf-8") as handle:
            extras = json.load(handle)
        intervals_by_code = extras.get("intervals", {})
        for test in tests:
            intervals = intervals_by_code.get(test["loincCode"])
            if intervals:
                test["intervals"] = intervals
        for conv in extras.get("unitConversions", []):
            for unit in (conv["fromUnit"], conv["toUnit"]):
                units.setdefault(unit, unit)

    dataset = {
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "loinc",
        "source": "LOINC (Regenstrief Institute)",
        "version": args.version,
        "license": "LOINC licence — see loinc.org/license",
        "labTests": tests,
        "units": [
            {"code": code, "display": display, "system": "UCUM"}
            for code, display in sorted(units.items())
        ],
    }
    if extras.get("unitConversions"):
        dataset["unitConversions"] = extras["unitConversions"]
    with open(args.output, "w", encoding="utf-8") as handle:
        json.dump(dataset, handle, indent=1)
    print(
        f"wrote {args.output}: {len(tests)} lab terms, {len(units)} units",
        file=sys.stderr,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
