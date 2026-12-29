#!/usr/bin/env python3
"""Release helper: semantic version from Conventional Commits, changelog, version bump.

    python tools/sdd_release.py template-version  # inherited template baseline
    python tools/sdd_release.py template-bump major|minor|patch  # upstream only
    python tools/sdd_release.py next              # print the next version
    python tools/sdd_release.py notes             # draft changelog lines since the last tag
    python tools/sdd_release.py prepare [X.Y.Z]   # changelog + version file, no commit, no tag
    python tools/sdd_release.py section X.Y.Z     # print that version's changelog section

Version rule (SemVer): a commit with `!` after the type or a `BREAKING CHANGE:`
footer → major; `feat` → minor; anything else (fix, perf, ...) → patch.
Before 1.0.0, breaking changes bump the minor version.
Requirement IDs from commit bodies (`Refs: FR-012`) are appended to each line.
Standard library only, Python 3.11+.
"""

from __future__ import annotations

import re
import subprocess
import sys
import tomllib
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CHANGELOG = ROOT / "CHANGELOG.adoc"
COMMIT_RE = re.compile(r"^(?P<type>\w+)(?:\((?P<scope>[^)]*)\))?(?P<bang>!)?:\s*(?P<subject>.+)$")
ID_RE = re.compile(r"\b(?:STK|NEED|FR|NFR|US|TC|ADR)-\d+\b")
SECTIONS = {
    "feat": "Added",
    "fix": "Fixed",
    "perf": "Changed",
    "refactor": "Changed",
    "revert": "Removed",
    "security": "Security",
}
ORDER = ["Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"]


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=False).stdout.strip()


def last_tag() -> str | None:
    return git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*") or None


def commits(since: str | None) -> list[tuple[str, str]]:
    rng = f"{since}..HEAD" if since else "HEAD"
    raw = git("log", rng, "--no-merges", "--format=%s%x1f%b%x1e")
    out = []
    for entry in raw.split("\x1e"):
        if entry.strip():
            subject, _, body = entry.strip().partition("\x1f")
            out.append((subject.strip(), body.strip()))
    return out


def bump(version: str, items: list[tuple[str, str]]) -> str:
    major, minor, patch = (int(x) for x in version.split("."))
    level = 0
    for subject, body in items:
        m = COMMIT_RE.match(subject)
        if m and (m.group("bang") or "BREAKING CHANGE:" in body):
            level = max(level, 3)
        elif m and m.group("type") == "feat":
            level = max(level, 2)
        else:
            level = max(level, 1)
    if level == 3 and major == 0:
        level = 2
    if level == 3:
        return f"{major + 1}.0.0"
    if level == 2:
        return f"{major}.{minor + 1}.0"
    if level == 1:
        return f"{major}.{minor}.{patch + 1}"
    return version


def current_version() -> str:
    tag = last_tag()
    return tag[1:] if tag else "0.0.0"


def notes(items: list[tuple[str, str]]) -> dict[str, list[str]]:
    grouped: dict[str, list[str]] = {}
    for subject, body in items:
        m = COMMIT_RE.match(subject)
        if not m or m.group("type") in {"docs", "test", "ci", "chore", "build", "style"}:
            continue
        section = SECTIONS.get(m.group("type"), "Changed")
        ids = sorted(set(ID_RE.findall(subject + " " + body)))
        line = m.group("subject").rstrip(".")
        if m.group("bang") or "BREAKING CHANGE:" in body:
            line = "*Breaking:* " + line
        if ids:
            line += f" ({', '.join(ids)})"
        grouped.setdefault(section, []).append(line)
    return grouped


def render(grouped: dict[str, list[str]]) -> str:
    parts = []
    for section in ORDER:
        if grouped.get(section):
            parts.append(f"=== {section}\n\n" + "\n".join(f"* {x}" for x in grouped[section]) + "\n")
    return "\n".join(parts)


def unreleased(text: str) -> tuple[int, int]:
    start = text.index("== [Unreleased]")
    nxt = text.find("\n== [", start + 1)
    return start, (nxt + 1 if nxt != -1 else len(text))


def set_version(version: str) -> str | None:
    state = ROOT / ".sdd" / "profile"
    if not state.exists():
        return None
    cfg = tomllib.loads((ROOT / "profiles" / state.read_text().strip() / "profile.toml").read_text())
    if "version_file" not in cfg:
        return None
    path = ROOT / cfg["version_file"]
    text = path.read_text(encoding="utf-8")
    m = re.search(cfg["version_pattern"], text)
    if not m:
        sys.exit(f"version pattern not found in {cfg['version_file']}")
    path.write_text(text[: m.start(1)] + version + text[m.end(1) :], encoding="utf-8")
    return cfg["version_file"]


def prepare(version: str | None) -> int:
    items = commits(last_tag())
    version = version or bump(current_version(), items)
    text = CHANGELOG.read_text(encoding="utf-8")
    start, end = unreleased(text)
    body = text[start:end].split("\n", 1)[1].strip()
    if not body:
        body = render(notes(items)).strip()
    if not body:
        print("nothing to release")
        return 1
    new = f"== [Unreleased]\n\n== [{version}] - {date.today().isoformat()}\n\n{body}\n\n"
    CHANGELOG.write_text(text[:start] + new + text[end:].lstrip("\n"), encoding="utf-8")
    changed = set_version(version)
    print(f"prepared {version}: CHANGELOG.adoc" + (f", {changed}" if changed else ""))
    print(f"next: review, commit 'chore(release): v{version}', then tag v{version} and push the tag")
    return 0


def section(version: str) -> int:
    text = CHANGELOG.read_text(encoding="utf-8")
    m = re.search(rf"^== \[{re.escape(version)}\][^\n]*\n(.*?)(?=^== \[|\Z)", text, re.S | re.M)
    if not m:
        print(f"no changelog section for {version}", file=sys.stderr)
        return 1
    print(m.group(1).strip())
    return 0


TEMPLATE_VERSION = Path(".sdd/template-version")
INCREMENTS = ("major", "minor", "patch")


def template_version(root: Path) -> str:
    version = (root / TEMPLATE_VERSION).read_text(encoding="utf-8").removesuffix("\n")
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
        raise ValueError("expected X.Y.Z without leading zeros")
    return version


def template_command(argv: list[str]) -> int:
    if argv != ["template-version"] and not (
        len(argv) == 2 and argv[0] == "template-bump" and argv[1] in INCREMENTS
    ):
        print("expected template-version or template-bump major|minor|patch", file=sys.stderr)
        return 2
    try:
        version = template_version(ROOT)
        if argv[0] == "template-bump":
            parts = version.split(".")
            i = INCREMENTS.index(argv[1])
            parts[i:] = [str(int(parts[i]) + 1)] + ["0"] * (2 - i)
            version = ".".join(parts)
            (ROOT / TEMPLATE_VERSION).write_text(version + "\n", encoding="utf-8")
    except (OSError, ValueError) as exc:
        print(f"{TEMPLATE_VERSION}: {exc}", file=sys.stderr)
        return 1
    print(version)
    return 0


def main(argv: list[str]) -> int:
    cmd = argv[0] if argv else ""
    if cmd in {"template-version", "template-bump"}:
        return template_command(argv)
    if cmd == "next":
        print(bump(current_version(), commits(last_tag())))
        return 0
    if cmd == "notes":
        print(render(notes(commits(last_tag()))) or "no user-visible changes")
        return 0
    if cmd == "prepare":
        return prepare(argv[1] if len(argv) > 1 else None)
    if cmd == "section" and len(argv) > 1:
        return section(argv[1])
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
