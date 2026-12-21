#!/usr/bin/env python3
"""Apply a language profile and run its commands.

    python tools/sdd_profile.py list            # available profiles
    python tools/sdd_profile.py apply python    # copy skeleton, remember choice
    python tools/sdd_profile.py apply python --files  # restore deleted skeleton files
    python tools/sdd_profile.py run test        # run the profile's test command
    python tools/sdd_profile.py current         # print the active profile

A profile lives in profiles/<name>/ and has a profile.toml with the commands
`setup`, `lint`, `test` (and optionally `format`), optional `trace_code`,
`trace_tests` and `dependabot` (package ecosystem, or a list of tables with
`ecosystem` and `directory`), plus a skeleton/ folder that is copied into the
repository root without overwriting existing files.
Standard library only, Python 3.11+.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROFILES = ROOT / "profiles"
STATE = ROOT / ".sdd" / "profile"


def current() -> str | None:
    return STATE.read_text(encoding="utf-8").strip() if STATE.exists() else None


def load(name: str) -> dict:
    path = PROFILES / name / "profile.toml"
    if not path.exists():
        sys.exit(f"unknown profile '{name}'; see `list`")
    return tomllib.loads(path.read_text(encoding="utf-8"))


def apply(name: str, files: bool = True) -> int:
    load(name)
    skel = PROFILES / name / "skeleton"
    if current() == name and files:
        print(f"profile '{name}' is already active; skeleton files are not copied again")
        print(f"(use `apply {name} --files` to restore deleted skeleton files)")
        files = False
    for src in sorted(skel.rglob("*")) if files else []:
        if src.is_dir():
            continue
        dst = ROOT / src.relative_to(skel)
        if dst.exists():
            print(f"keep   {dst.relative_to(ROOT)} (exists)")
            continue
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
        print(f"create {dst.relative_to(ROOT)}")
    eco = load(name).get("dependabot", [])
    for entry in [{"ecosystem": eco}] if isinstance(eco, str) else eco:
        add_dependabot(entry["ecosystem"], entry.get("directory", "/"))
    STATE.parent.mkdir(exist_ok=True)
    STATE.write_text(name + "\n", encoding="utf-8")
    print(f"profile '{name}' active; next: python tools/sdd_profile.py run setup")
    return 0


def add_dependabot(ecosystem: str, directory: str = "/") -> None:
    """Append the profile's package ecosystem to .github/dependabot.yml once."""
    path = ROOT / ".github" / "dependabot.yml"
    if not path.exists():
        return
    text = path.read_text(encoding="utf-8")
    if f"package-ecosystem: {ecosystem}" in text:
        return
    block = (
        f"  - package-ecosystem: {ecosystem}\n"
        f"    directory: {directory}\n"
        "    schedule:\n"
        "      interval: weekly\n"
        "    open-pull-requests-limit: 5\n"
    )
    path.write_text(text.rstrip("\n") + "\n" + block, encoding="utf-8")
    print(f"update .github/dependabot.yml (+{ecosystem})")


def run(step: str) -> int:
    name = current()
    if not name:
        print(f"no profile applied; skipping '{step}'")
        return 0
    cmd = load(name).get(step)
    if not cmd:
        print(f"profile '{name}' has no '{step}' command; skipping")
        return 0
    print(f"$ {cmd}", flush=True)
    return subprocess.call(cmd, shell=True, cwd=ROOT)


def main(argv: list[str]) -> int:
    if not argv or argv[0] in {"-h", "--help"}:
        print(__doc__)
        return 0
    cmd, rest = argv[0], argv[1:]
    if cmd == "list":
        for p in sorted(PROFILES.glob("*/profile.toml")):
            print(f"{p.parent.name:8} {load(p.parent.name).get('description', '')}")
        return 0
    if cmd == "current":
        print(current() or "none")
        return 0
    if cmd == "apply" and rest:
        if "--files" in rest:
            STATE.unlink(missing_ok=True)
        return apply(rest[0])
    if cmd == "run" and rest:
        return run(rest[0])
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
