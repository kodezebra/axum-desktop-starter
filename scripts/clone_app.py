#!/usr/bin/env python3
"""Clone this template into a new app with a renamed identity.

Stdlib only, no network, no installs are run. Internal crate/folder names
(app-core, app, app-ui) intentionally stay generic in every clone; only the
product identity surface changes:

  crates/app-core/src/identity.rs   APP_NAME, APP_SLUG, QUALIFIER,
                                    ORGANIZATION, DEFAULT_PORT
  src-tauri/discovery/discovery.html  DEFAULT_PORT
  installer/windows-server.iss      DataOrg, DataApp, DefaultPort ([Code])
  src-tauri/tauri.conf.json         productName, identifier, window title
  web/package.json                  package name
  README.md                         heading

The demo notes slice is *not* renamed or removed — replacing it with your
domain is a manual step (checklist printed at the end).
"""

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

EXCLUDE_NAMES = {
    ".git",
    "target",
    "node_modules",
    "dist",
    "dist-tauri",
    "gen",
    "runtime.json",
}
EXCLUDE_SUFFIXES = (".log",)


def ignore(_dir: str, names: list[str]) -> list[str]:
    return [
        n
        for n in names
        if n in EXCLUDE_NAMES or n.endswith(EXCLUDE_SUFFIXES)
    ]


def replacements(name: str, slug: str, app_id: str, port: int) -> list[tuple[str, str, str]]:
    qualifier, organization, _ = app_id.split(".")
    return [
        # (relative path, regex, replacement)
        (
            "crates/app-core/src/identity.rs",
            r'pub const APP_NAME: &str = ".*";',
            f'pub const APP_NAME: &str = "{name}";',
        ),
        (
            "crates/app-core/src/identity.rs",
            r'pub const APP_SLUG: &str = ".*";',
            f'pub const APP_SLUG: &str = "{slug}";',
        ),
        (
            "crates/app-core/src/identity.rs",
            r'pub const QUALIFIER: &str = ".*";',
            f'pub const QUALIFIER: &str = "{qualifier}";',
        ),
        (
            "crates/app-core/src/identity.rs",
            r'pub const ORGANIZATION: &str = ".*";',
            f'pub const ORGANIZATION: &str = "{organization}";',
        ),
        (
            "crates/app-core/src/identity.rs",
            r"pub const DEFAULT_PORT: u16 = \d+;",
            f"pub const DEFAULT_PORT: u16 = {port};",
        ),
        (
            "src-tauri/discovery/discovery.html",
            r"const DEFAULT_PORT = \d+;",
            f"const DEFAULT_PORT = {port};",
        ),
        (
            "installer/windows-server.iss",
            r"DataOrg = '.*';",
            f"DataOrg = '{organization}';",
        ),
        (
            "installer/windows-server.iss",
            r"DataApp = '.*';",
            f"DataApp = '{slug}';",
        ),
        (
            "installer/windows-server.iss",
            r"DefaultPort = '\d+';",
            f"DefaultPort = '{port}';",
        ),
        (
            "src-tauri/tauri.conf.json",
            r'"productName": ".*"',
            f'"productName": "{name}"',
        ),
        (
            "src-tauri/tauri.conf.json",
            r'"identifier": ".*"',
            f'"identifier": "{app_id}"',
        ),
        (
            "src-tauri/tauri.conf.json",
            r'"title": ".*"',
            f'"title": "{name}"',
        ),
        (
            "web/package.json",
            r'"name": "[^"]*-web"',
            f'"name": "{slug}-web"',
        ),
        (
            "README.md",
            r"^# .*",
            f"# {name}",
        ),
    ]


def apply_replacements(root: Path, reps: list[tuple[str, str, str]], dry_run: bool) -> list[str]:
    changed = []
    for rel, pattern, repl in reps:
        path = root / rel
        if not path.is_file():
            raise SystemExit(f"error: expected file missing: {rel}")
        text = path.read_text(encoding="utf-8")
        new_text, count = re.subn(pattern, repl, text, count=1, flags=re.MULTILINE)
        if count != 1:
            raise SystemExit(
                f"error: pattern {pattern!r} matched {count} times in {rel} (expected exactly 1); "
                "template drift? update scripts/clone_app.py"
            )
        if not dry_run:
            path.write_text(new_text, encoding="utf-8")
        changed.append(rel)
    return changed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True, help='Display name, e.g. "Clinic"')
    parser.add_argument("--slug", required=True, help="URL/data slug, e.g. clinic (a-z, 0-9, -, 2-31 chars)")
    parser.add_argument("--id", required=True, help="Reverse-domain id with exactly 3 labels, e.g. com.example.clinic")
    parser.add_argument("--port", type=int, default=8899, help="Default port (1024-65535)")
    parser.add_argument("--target", help="Destination directory (default: ../<slug>)")
    parser.add_argument("--force", action="store_true", help="Write into an existing non-empty target")
    parser.add_argument("--dry-run", action="store_true", help="Validate and print replacements without writing")
    parser.add_argument("--init-git", action="store_true", help="Run git init in the target (no commit)")
    args = parser.parse_args()

    if not re.fullmatch(r"[a-z][a-z0-9-]{1,30}", args.slug):
        parser.error("--slug must match ^[a-z][a-z0-9-]{1,30}$")
    if not re.fullmatch(r"[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*){2}", args.id):
        parser.error("--id must be exactly 3 labels, e.g. com.example.clinic")
    if not (1024 <= args.port <= 65535):
        parser.error("--port must be between 1024 and 65535")
    if any(c in args.name for c in '"\\\n'):
        parser.error('--name must not contain quotes, backslashes, or newlines')

    source = Path(__file__).resolve().parent.parent
    target = Path(args.target).expanduser() if args.target else (source.parent / args.slug).resolve()
    if target.resolve() == source:
        parser.error("--target must differ from the template directory")

    reps = replacements(args.name, args.slug, args.id, args.port)

    if args.dry_run:
        changed = apply_replacements(source, reps, dry_run=True)
        print(f"dry-run: {len(changed)} replacements would apply:")
        for rel in changed:
            print(f"  {rel}")
        return 0

    if target.exists() and any(target.iterdir()) and not args.force:
        print(f"error: target exists and is not empty: {target} (use --force to overwrite into it)", file=sys.stderr)
        return 2

    shutil.copytree(source, target, ignore=ignore, dirs_exist_ok=True)
    changed = apply_replacements(target, reps, dry_run=False)

    if args.init_git:
        subprocess.run(["git", "init", "-q"], cwd=target, check=False)

    print(f"cloned template -> {target}")
    print(f"identity: name={args.name!r} slug={args.slug!r} id={args.id!r} port={args.port}")
    print(f"replacements applied in {len(set(changed))} files")
    print()
    print("Next steps (manual, in the clone):")
    print("  1. Replace the demo notes slice with your domain:")
    print("     crates/app-core/src/domain.rs, services.rs, migrations/0001_notes.sql (rewrite pre-release),")
    print("     crates/app/src/api.rs note routes, web/src/App.svelte, web/src/lib/api.ts")
    print("  2. cd web && bun install && bun run build")
    print("  3. cargo test --workspace")
    print("  4. cargo run --bin app-server   (first visit creates the first admin account)")
    print("  5. Adjust seeded role permissions in Diagnostics (Users/Roles) for your deployment")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
