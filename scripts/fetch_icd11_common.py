#!/usr/bin/env python3
"""Fetch ICD-11 MMS entries for the common diagnoses only.

The full MMS is ~17k entities; this clinic needs the common ones. The
working list is the seeded local diagnosis catalogue (the ICD-10
descriptions the clinic already uses, 727 entries in app.sqlite
`diagnosis_catalogue`). Each description is matched against the WHO
ICD-11 search API (full title first, then progressively trimmed
queries — WHO search returns nothing for some multi-word queries),
scored, and only accepted matches (plus their parent chapters/blocks)
are fetched in full and written as a Dr Oryx reference dataset.

Usage:
    python3 scripts/fetch_icd11_common.py icd11.json \
        [--db ~/.local/share/droryx/app.sqlite | --titles-file titles.txt] \
        [--release 2026-01] [--workers 6] [--min-score 55] \
        [--report match-report.json] [--limit N]

Credentials: ICD11_CLIENT_ID / ICD11_CLIENT_SECRET in the environment
(the build script also reads a repo-root .env). A JSON match report
lists every accepted match (with its score) and every unmatched
description with its best candidate, so the curation is auditable.
"""

import argparse
import collections
import concurrent.futures
import json
import os
import re
import sqlite3
import sys
import threading
import urllib.error
import urllib.parse

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fetch_icd11 import API_ROOT, TOKEN_URL, call, entity_id, localized  # noqa: E402

QUALIFIERS = {"unspecified", "other", "specified", "nec", "nos"}
STOPWORDS = {"and", "or", "of", "the", "with", "in", "on", "by", "at", "to", "a", "an"}


def tokens(text: str) -> list[str]:
    return re.findall(r"[a-z0-9]+", re.sub(r"<[^>]+>", " ", text or "").lower())


def content_tokens(text: str) -> list[str]:
    return [t for t in tokens(text) if t not in STOPWORDS]


def entity_code(data: dict) -> str:
    # API v2 entity payloads carry the MMS code as `code`.
    return str(data.get("theCode") or data.get("code") or "").strip()


def score(query: list[str], hit_title: str, code: str) -> float:
    if "/" in code:  # postcoordinated combination, not a stem entry
        return -999.0
    q_list = [t for t in query if t not in STOPWORDS]
    h_list = content_tokens(hit_title)
    q, h = set(q_list), set(h_list)
    if not q or not h:
        return -999.0
    if q_list == h_list:
        return 100.0
    value = 70.0 * len(q & h) / len(q | h)
    if q <= h:
        value += 20
    elif h <= q:
        value += 15
    if code.endswith((".Z", ".Y")) and not ({"unspecified", "other"} & q):
        value -= 4  # residual categories unless the query asks for them
    if ("unspecified" in h) != ("unspecified" in q):
        value -= 5
    return min(100.0, value)


def query_variants(title: str) -> list[str]:
    words = re.findall(r"[A-Za-z0-9']+", title)
    variants = [title]
    trimmed = [w for w in words if w.lower() not in QUALIFIERS]
    if trimmed and trimmed != words:
        variants.append(" ".join(trimmed))
    if words:
        variants.append(max(words, key=len))
        content = trimmed or words
        pair = f"{content[0]} {content[-1]}"
        if pair.lower() != title.lower():
            variants.append(pair)
    seen: set[str] = set()
    out = []
    for variant in variants:
        if variant.lower() not in seen:
            seen.add(variant.lower())
            out.append(variant)
    return out[:4]


class Client:
    """ICD API client with shared token refresh (401-safe under threads)."""

    def __init__(self, client_id: str, client_secret: str):
        self._body = urllib.parse.urlencode({
            "grant_type": "client_credentials",
            "client_id": client_id,
            "client_secret": client_secret,
            "scope": "icdapi_access",
        }).encode()
        self._lock = threading.Lock()
        self._token_box: dict[str, str] = {}

    def _fetch_token(self) -> None:
        self._token_box["token"] = call(
            TOKEN_URL, data=self._body,
            headers={"Content-Type": "application/x-www-form-urlencoded"},
        )["access_token"]

    def _headers(self) -> dict:
        if "token" not in self._token_box:
            with self._lock:
                if "token" not in self._token_box:
                    self._fetch_token()
        return {
            "Authorization": f"Bearer {self._token_box['token']}",
            "Accept": "application/json",
            "Accept-Language": "en",
            "API-Version": "v2",
        }

    def get(self, url: str) -> dict:
        for attempt in range(2):
            try:
                return call(url, headers=self._headers())
            except urllib.error.HTTPError as error:
                if error.code == 401 and attempt == 0:
                    with self._lock:
                        self._fetch_token()
                    continue
                raise
        raise RuntimeError(f"could not fetch {url}")


def load_titles(args) -> list[tuple[str, str]]:
    if args.titles_file:
        titles = []
        for line in open(args.titles_file, encoding="utf-8"):
            line = line.strip()
            if line:
                titles.append(("", line))
        return titles
    path = os.path.expanduser(args.db)
    conn = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        rows = conn.execute(
            "SELECT icd10_code, description FROM diagnosis_catalogue "
            "WHERE is_seeded = 1 ORDER BY description"
        ).fetchall()
    finally:
        conn.close()
    return [(code or "", desc) for code, desc in rows]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", help="dataset JSON to write")
    parser.add_argument("--db", default="~/.local/share/droryx/app.sqlite")
    parser.add_argument("--titles-file", default="", help="one diagnosis per line (overrides --db)")
    parser.add_argument("--release", default=os.environ.get("ICD11_RELEASE", "2026-01"))
    parser.add_argument("--workers", type=int, default=6)
    parser.add_argument("--min-score", type=float, default=45)
    parser.add_argument("--report", default="", help="match-report JSON to write")
    parser.add_argument(
        "--overrides", default="",
        help="JSON with manual code overrides and rejections (scripts/icd11_match_overrides.json)",
    )
    parser.add_argument("--limit", type=int, default=0, help="only N titles (smoke test)")
    args = parser.parse_args()

    client_id = os.environ.get("ICD11_CLIENT_ID", "")
    client_secret = os.environ.get("ICD11_CLIENT_SECRET", "")
    if not client_id or not client_secret:
        print("error: set ICD11_CLIENT_ID and ICD11_CLIENT_SECRET in the environment", file=sys.stderr)
        return 1

    titles = load_titles(args)
    if args.limit:
        titles = titles[: args.limit]
    overrides_cfg = {}
    if args.overrides:
        with open(args.overrides, encoding="utf-8") as handle:
            overrides_cfg = json.load(handle)
    curated_overrides = overrides_cfg.get("overrides", {})
    curated_rejects = set(overrides_cfg.get("reject", []))
    extra_codes = overrides_cfg.get("extraCodes", [])

    client = Client(client_id, client_secret)
    root_url = API_ROOT.format(release=args.release)
    search_url = root_url + "/search"

    def norm_uri(uri: str) -> str:
        # Entity parent URIs come back http:// while API_ROOT is https://.
        return "https://" + uri[len("http://"):] if uri.startswith("http://") else uri

    def is_root(uri: str) -> bool:
        return norm_uri(uri) == norm_uri(root_url)

    def search_variant(variant: str) -> list[dict]:
        # Flexi mode: plain GET searches intermittently return no
        # destinations; queries fetched with these params match.
        params = {"q": variant, "useFlexiMode": "true", "flatResults": "true"}
        url = search_url + "?" + urllib.parse.urlencode(params)
        return client.get(url).get("destinationEntities") or []

    def hit_uri(hit: dict) -> str:
        # `id` can be a composite "stem & extension" string; the
        # fetchable entity URI is stemId (or the http URI inside id).
        stem = str(hit.get("stemId") or "")
        if stem.startswith("http"):
            return stem
        urls = re.findall(r"https?://\S+", str(hit.get("id") or ""))
        return urls[-1] if urls else ""

    def match(item: tuple[str, str]) -> dict:
        icd10, description = item
        if icd10 in curated_rejects:
            return {
                "icd10": icd10, "description": description, "score": None,
                "code": None, "title": None, "uri": None, "curated": "rejected",
            }
        override = curated_overrides.get(icd10)
        if override:
            want_code = override["code"] if isinstance(override, dict) else override
            phrase = override.get("query", description) if isinstance(override, dict) else description
            for hit in search_variant(phrase):
                if str(hit.get("theCode") or "") != want_code:
                    continue
                uri = hit_uri(hit)
                if not uri:
                    continue
                clean = re.sub(r"<[^>]+>", "", str(hit.get("title") or ""))
                return {
                    "icd10": icd10, "description": description, "score": 100.0,
                    "code": want_code, "title": clean, "uri": uri,
                    "curated": "override",
                }
            raise RuntimeError(
                f"curated ICD-11 override for {icd10} ({want_code}) not found via '{phrase}'"
            )
        query = tokens(description)
        best = None
        seen_hits: set[str] = set()
        # Score across every query variant: the full-title search
        # sometimes returns only postcoordinated combinations while a
        # trimmed variant surfaces the stem entry (and vice versa).
        for variant in query_variants(description):
            for hit in search_variant(variant):
                uri = hit_uri(hit)
                if uri in seen_hits:
                    continue
                seen_hits.add(uri)
                code = str(hit.get("theCode") or "")
                value = score(query, str(hit.get("title") or ""), code)
                if best is None or value > best[0]:
                    best = (value, code, str(hit.get("title") or ""), uri)
            if best is not None and best[0] >= args.min_score:
                break
        clean_title = re.sub(r"<[^>]+>", "", best[2]) if best else ""
        return {
            "icd10": icd10,
            "description": description,
            "score": round(best[0], 1) if best else None,
            "code": best[1] if best else None,
            "title": clean_title or None,
            "uri": best[3] if best else None,
        }

    print(f"matching {len(titles)} diagnoses…", file=sys.stderr, flush=True)
    counter = {"n": 0}
    counter_lock = threading.Lock()

    def match_with_progress(item: tuple[str, str]) -> dict:
        result = match(item)
        with counter_lock:
            counter["n"] += 1
            if counter["n"] % 100 == 0:
                print(f"matched {counter['n']}/{len(titles)}…", file=sys.stderr, flush=True)
        return result

    with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
        matches = list(pool.map(match_with_progress, titles))
    accepted = [m for m in matches if m["uri"] and m["score"] >= args.min_score]
    rejected = [m for m in matches if m not in accepted]
    print(f"matched {len(accepted)}, unmatched {len(rejected)}", file=sys.stderr, flush=True)

    # Extra clinically common ICD-11 stems to include even when no seeded
    # ICD-10 description maps to them (e.g. sepsis, shigellosis, syphilis).
    extra_uris: list[str] = []
    for item in extra_codes:
        want_code = item["code"]
        phrase = item.get("query", want_code)
        hit = next(
            (h for h in search_variant(phrase)
             if str(h.get("theCode") or "") == want_code and hit_uri(h)),
            None,
        )
        if hit is None:
            raise RuntimeError(
                f"extra ICD-11 code {want_code} not found via '{phrase}'"
            )
        extra_uris.append(hit_uri(hit))

    cache: dict[str, dict] = {}

    def fetch_uris(uris: list[str]) -> None:
        todo = [u for u in dict.fromkeys(uris)
                if u and " " not in u and u.startswith("http")
                and u not in cache and not is_root(u)]
        if not todo:
            return
        with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
            fetched = list(pool.map(client.get, todo))
        for uri, data in zip(todo, fetched):
            cache[uri] = data

    fetch_uris([m["uri"] for m in accepted] + extra_uris)
    frontier = [p for m in accepted for p in (cache[m["uri"]].get("parent") or [])]
    frontier += [p for u in extra_uris for p in (cache[u].get("parent") or [])]
    while True:
        fetch_uris(frontier)
        nxt = [p for uri in frontier if uri in cache
               for p in (cache[uri].get("parent") or [])]
        todo = [u for u in nxt if u not in cache and not is_root(u)]
        if not todo:
            break
        frontier = todo
    print(f"fetched {len(cache)} entities (matches + ancestors)", file=sys.stderr, flush=True)

    def record_id(uri: str) -> str:
        code = entity_code(cache[uri])
        return f"icd11:{code}" if code else f"icd11:entity:{entity_id(uri)}"

    def chapter_of(uri: str) -> str | None:
        # Shortest upward path to the MMS root; the node just below the
        # root on that path is the chapter.
        level = [uri]
        seen_dirs = {uri}
        while level:
            parents = []
            for node in level:
                for parent in cache.get(node, {}).get("parent") or []:
                    if is_root(parent):
                        title = localized(cache[node].get("title"))
                        if title:
                            return title
                    if parent in cache and parent not in seen_dirs:
                        seen_dirs.add(parent)
                        parents.append(parent)
            level = parents
        return None

    records = []
    written: set[str] = set()
    for uri, data in cache.items():
        rid = record_id(uri)
        if rid in written:
            continue
        written.add(rid)
        code = entity_code(data)
        title = localized(data.get("title"))
        parents = []
        for parent_uri in data.get("parent") or []:
            if parent_uri in cache:
                parent_id = record_id(parent_uri)
                if parent_id != rid and parent_id not in parents:
                    parents.append(parent_id)
        synonym_terms = [localized(s) for s in data.get("synonym", []) or []]
        if not synonym_terms:
            synonym_terms = [
                localized(t.get("label"))
                for t in data.get("indexTerm", []) or []
                if isinstance(t, dict)
            ]
        records.append({
            "id": rid,
            "whoEntityId": entity_id(uri),
            "whoUri": uri,
            "icd11Code": code or None,
            "title": title or code or entity_id(uri),
            "definition": localized(data.get("definition")) or None,
            "chapter": chapter_of(uri),
            "release": args.release,
            "parents": parents,
            "synonyms": [
                {"term": term, "kind": "synonym"} for term in synonym_terms if term
            ],
        })
    records.sort(key=lambda r: (r["icd11Code"] or "", r["title"]))

    dataset = {
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "icd11_mms",
        "source": "WHO ICD-11 MMS",
        "version": args.release,
        "license": "WHO ICD-11 licence (attribution required)",
        "diagnoses": records,
    }
    tmp_output = args.output + ".tmp"
    with open(tmp_output, "w", encoding="utf-8") as handle:
        json.dump(dataset, handle, indent=1)
    os.replace(tmp_output, args.output)
    print(f"wrote {args.output}: {len(records)} diagnoses", file=sys.stderr, flush=True)

    if args.report:
        # Report the fetched entity's code (stem), which is what the
        # dataset record carries when the hit was an extension code.
        code_by_uri = {uri: entity_code(data) for uri, data in cache.items()}
        report = {
            "matched": [
                {"icd10": m["icd10"], "description": m["description"],
                 "icd11Code": code_by_uri.get(m["uri"]) or m["code"],
                 "title": m["title"], "score": m["score"]}
                | ({"curated": m["curated"]} if m.get("curated") else {})
                for m in accepted
            ],
            "unmatched": [
                {"icd10": m["icd10"], "description": m["description"],
                 "bestCode": m["code"], "bestTitle": m["title"], "bestScore": m["score"]}
                | ({"curated": m["curated"]} if m.get("curated") else {})
                for m in rejected
            ],
        }
        with open(args.report, "w", encoding="utf-8") as handle:
            json.dump(report, handle, indent=1)
            handle.write("\n")
        print(f"wrote {args.report}", file=sys.stderr, flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
