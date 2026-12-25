#!/usr/bin/env python3
"""Fetch the ICD-11 MMS classification and convert it to a Dr Oryx dataset.

Credentials come from the environment, never from a file in this repo:

    export ICD11_CLIENT_ID=...
    export ICD11_CLIENT_SECRET=...
    python3 scripts/fetch_icd11.py icd11_mms.json --release 2024-01

The release is the version segment of the ICD-11 browser URL
(https://icd.who.int/browse11/l-m/en). The output is the manifest accepted
by the Reference Library's "Import dataset" button. WHO identifiers,
entity URIs, MMS codes, titles, definitions, synonyms, chapters and the
MMS parent hierarchy are preserved; ICD-10 mappings are intentionally not
guessed (import WHO's mapping table separately when available).

Use --limit N for a smoke test against a handful of entities. For a lean
library use --per-chapter N (all chapters/blocks plus N entries each) or
--max-records M; rare diagnoses can still be added as facility customs.
"""

import argparse
import collections
import concurrent.futures
import http.client
import json
import os
import random
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

TOKEN_URL = "https://icdaccessmanagement.who.int/connect/token"
API_ROOT = "https://id.who.int/icd/release/11/{release}/mms"


def localized(value) -> str:
    if isinstance(value, dict):
        return str(value.get("@value") or "")
    if isinstance(value, str):
        return value
    return ""


def call(url: str, data=None, headers=None, retries: int = 6) -> dict:
    # The WHO API occasionally resets connections under concurrent load;
    # retry transient network failures (not just HTTP 429/5xx) with
    # exponential backoff plus jitter so parallel workers do not retry
    # in lockstep.
    for attempt in range(retries):
        try:
            request = urllib.request.Request(url, data=data, headers=headers or {})
            with urllib.request.urlopen(request, timeout=60) as response:
                return json.loads(response.read().decode("utf-8"))
        except urllib.error.HTTPError as error:
            retryable = error.code in (429, 500, 502, 503, 504)
            if retryable and attempt < retries - 1:
                time.sleep(min(30, 2**attempt) + random.uniform(0, 1))
                continue
            raise
        except (urllib.error.URLError, http.client.HTTPException, OSError) as error:
            if attempt < retries - 1:
                time.sleep(min(30, 2**attempt) + random.uniform(0, 1))
                continue
            raise RuntimeError(f"could not fetch {url}: {error}") from error
    raise RuntimeError(f"could not fetch {url}")


def entity_id(url: str) -> str:
    return url.rstrip("/").rsplit("/", 1)[-1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", help="dataset JSON to write")
    parser.add_argument(
        "--release",
        default=os.environ.get("ICD11_RELEASE", ""),
        help="ICD-11 release, e.g. 2024-01 (or ICD11_RELEASE)",
    )
    parser.add_argument("--limit", type=int, default=0, help="stop after N entities")
    parser.add_argument(
        "--per-chapter",
        type=int,
        default=0,
        help="keep every chapter/group node plus at most N entries per chapter",
    )
    parser.add_argument(
        "--max-records",
        type=int,
        default=0,
        help="global cap on non-group entries (groups are always kept)",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=1,
        help="concurrent fetches per BFS level (the WHO API tolerates 4-8; "
        "output order is unchanged)",
    )
    parser.add_argument(
        "--state-file",
        default="",
        help="checkpoint BFS state here after every level (JSON)",
    )
    parser.add_argument(
        "--resume",
        action="store_true",
        help="resume from --state-file checkpoint if one exists",
    )
    args = parser.parse_args()
    if not args.release:
        print("error: --release (or ICD11_RELEASE) is required", file=sys.stderr)
        return 1
    client_id = os.environ.get("ICD11_CLIENT_ID", "")
    client_secret = os.environ.get("ICD11_CLIENT_SECRET", "")
    if not client_id or not client_secret:
        print(
            "error: set ICD11_CLIENT_ID and ICD11_CLIENT_SECRET in the environment",
            file=sys.stderr,
        )
        return 1

    body = urllib.parse.urlencode(
        {
            "grant_type": "client_credentials",
            "client_id": client_id,
            "client_secret": client_secret,
            "scope": "icdapi_access",
        }
    ).encode()
    # Access tokens expire mid-fetch on a full run; refresh on 401
    # (guarded so concurrent workers share one refresh).
    token_lock = threading.Lock()
    token_box: dict[str, str] = {}

    def fetch_token() -> None:
        token_box["token"] = call(
            TOKEN_URL,
            data=body,
            headers={"Content-Type": "application/x-www-form-urlencoded"},
        )["access_token"]

    def get_headers() -> dict:
        if "token" not in token_box:
            with token_lock:
                if "token" not in token_box:
                    fetch_token()
        return {
            "Authorization": f"Bearer {token_box['token']}",
            "Accept": "application/json",
            "Accept-Language": "en",
            "API-Version": "v2",
        }

    def get_json(url: str) -> dict:
        for attempt in range(2):
            try:
                return call(url, headers=get_headers())
            except urllib.error.HTTPError as error:
                if error.code == 401 and attempt == 0:
                    with token_lock:
                        fetch_token()
                    continue
                raise
        raise RuntimeError(f"could not fetch {url}")

    root_url = API_ROOT.format(release=args.release)
    # Breadth-first, one level at a time: (url, inherited chapter, is
    # chapter node, parent url). Level-synchronous fetching lets the
    # requests run concurrently while keeping the sequential BFS order
    # (and therefore the per-chapter subset selection) unchanged.
    frontier = []
    seen: set[str] = set()
    entities: dict[str, dict] = {}
    resumed = False
    if args.resume and args.state_file and os.path.exists(args.state_file):
        with open(args.state_file, encoding="utf-8") as handle:
            state = json.load(handle)
        frontier = [tuple(item) for item in state["frontier"]]
        seen = set(state["seen"])
        entities = state["entities"]
        resumed = True
        print(f"resumed at {len(entities)} entities", file=sys.stderr, flush=True)
    if not resumed:
        root = get_json(root_url)
        frontier = [
            (url, None, True, root_url) for url in root.get("child", []) or []
        ]
    while frontier and (not args.limit or len(entities) < args.limit):
        candidates = []
        queued: set[str] = set()
        for item in frontier:
            if item[0] in seen or item[0] in queued:
                continue
            queued.add(item[0])
            candidates.append(item)
        batch = candidates
        if args.limit:
            batch = batch[: args.limit - len(entities)]
        rest = candidates[len(batch):]
        seen.update(item[0] for item in batch)
        if not batch:
            break
        if args.workers > 1 and len(batch) > 1:
            with concurrent.futures.ThreadPoolExecutor(
                max_workers=args.workers
            ) as pool:
                fetched = list(pool.map(lambda item: get_json(item[0]), batch))
        else:
            fetched = [get_json(item[0]) for item in batch]
        next_frontier = []
        for (url, chapter, is_chapter, parent), data in zip(batch, fetched):
            title = localized(data.get("title"))
            own_chapter = (title or chapter) if is_chapter else chapter
            entities[url] = {"data": data, "chapter": own_chapter, "parent": parent}
            for child in data.get("child", []) or []:
                next_frontier.append((child, own_chapter, False, url))
        if len(entities) % 500 < len(batch):
            print(f"fetched {len(entities)} entities…", file=sys.stderr, flush=True)
        # Unfetched remainder of this level stays ahead of the children
        # (plain BFS queue order), which also makes checkpoints exact.
        frontier = rest + next_frontier
        if args.state_file:
            tmp = args.state_file + ".tmp"
            with open(tmp, "w", encoding="utf-8") as handle:
                json.dump(
                    {"frontier": frontier, "seen": sorted(seen), "entities": entities},
                    handle,
                )
            os.replace(tmp, args.state_file)

    # Lean subset: keep every grouping node (chapters, blocks) and at most
    # N entries per chapter / M overall, so the library covers common work
    # without the full MMS. Rare entries remain addable as facility customs.
    if args.per_chapter or args.max_records:
        kept = {url for url, item in entities.items() if item["data"].get("child")}
        counts: collections.Counter = collections.Counter()
        leaves = 0
        for url, item in entities.items():
            if url in kept:
                continue
            chapter = item["chapter"] or ""
            if args.per_chapter and counts[chapter] >= args.per_chapter:
                continue
            if args.max_records and leaves >= args.max_records:
                continue
            kept.add(url)
            counts[chapter] += 1
            leaves += 1
        entities = {url: item for url, item in entities.items() if url in kept}
        print(
            f"kept {len(entities)} entities ({leaves} entries plus groups)",
            file=sys.stderr,
        )

    id_by_uri = {}
    for url, item in entities.items():
        # API v2 entity payloads carry the MMS code as `code`
        # (older payloads used `theCode`); accept either.
        code = str(item["data"].get("theCode") or item["data"].get("code") or "").strip()
        rid = f"icd11:{code}" if code else f"icd11:entity:{entity_id(url)}"
        id_by_uri[url] = rid

    diagnoses = []
    written: set[str] = set()
    for url, item in entities.items():
        data = item["data"]
        rid = id_by_uri[url]
        if rid in written:
            continue
        written.add(rid)
        code = str(data.get("theCode") or data.get("code") or "").strip()
        title = localized(data.get("title"))
        parents = []
        for parent_url in [item["parent"]] + list(data.get("parent", []) or []):
            parent = id_by_uri.get(parent_url)
            if parent and parent != rid and parent not in parents:
                parents.append(parent)
        # Synonyms arrive as `synonym` on older payloads and as
        # index-term labels on current ones.
        synonym_terms = [localized(s) for s in data.get("synonym", []) or []]
        if not synonym_terms:
            synonym_terms = [
                localized(t.get("label"))
                for t in data.get("indexTerm", []) or []
                if isinstance(t, dict)
            ]
        record = {
            "id": rid,
            "whoEntityId": entity_id(url),
            "whoUri": url,
            "icd11Code": code or None,
            "title": title or code or entity_id(url),
            "definition": localized(data.get("definition")) or None,
            "chapter": item["chapter"] or None,
            "release": args.release,
            "parents": parents,
            "synonyms": [
                {"term": term, "kind": "synonym"} for term in synonym_terms if term
            ],
        }
        diagnoses.append(record)

    dataset = {
        "format": "droryx-reference-dataset",
        "formatVersion": 1,
        "dataset": "icd11_mms",
        "source": "WHO ICD-11 MMS",
        "version": args.release,
        "license": "WHO ICD-11 licence (attribution required)",
        "diagnoses": diagnoses,
    }
    with open(args.output, "w", encoding="utf-8") as handle:
        json.dump(dataset, handle, indent=1)
    print(f"wrote {args.output}: {len(diagnoses)} diagnoses", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
