#!/usr/bin/env python3
"""Writes THIRD_PARTY_LICENSES.txt: the licences of everything the program contains (ADR-0139).

    python tools/third_party_licences.py            # write the file
    python tools/third_party_licences.py --check    # fail if the file is not current

Components: the Rust crates built into the program for the release platforms
(`cargo metadata`, licence files from the cargo registry), the npm packages of
`client/bundled-packages.json` (versions from `client/package-lock.json`, licence
files from `client/node_modules`; the client build fails if that list is
incomplete) and the Inter font. A licence text a crate does not ship comes from
`tools/licences/<crate>.txt`. Standard library only.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path

OUTPUT = "THIRD_PARTY_LICENSES.txt"

# The platforms the release workflow builds (NFR-007).
TARGETS = (
    "x86_64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
)

# The allow list of FR-1308 without MPL-2.0, which is only for build tools.
# Its order is the preference between the licences a component offers.
ALLOWED = (
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "0BSD",
    "Zlib",
    "Unicode-3.0",
    "BSL-1.0",
    "Unlicense",
    "CC0-1.0",
    "MIT-0",
    "BlueOak-1.0.0",
    "Apache-2.0 WITH LLVM-exception",
)
FONT_LICENCE = "OFL-1.1"

# Licences whose text can name a holder: every different wording is kept.
VARIANTS = ("BSD-2-Clause", "BSD-3-Clause")


class Refused(Exception):
    """A component that must not be passed on as it is (FR-1306)."""


@dataclass
class Component:
    kind: str
    name: str
    version: str
    licences: list[str]
    copyrights: list[str]
    texts: dict[str, str]
    notices: list[str] = field(default_factory=list)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")


def classify(text: str) -> set[str]:
    """The licences a licence file holds the text of."""
    flat = " ".join(text.lower().split())
    found = set()
    if "apache license" in flat and "version 2.0, january 2004" in flat:
        found.add("Apache-2.0")
    if "boost software license" in flat:
        found.add("BSL-1.0")
    elif "permission is hereby granted, free of charge" in flat:
        found.add("MIT")
    if "redistribution and use in source and binary forms" in flat:
        third = "neither the name" in flat or "endorse or promote" in flat
        found.add("BSD-3-Clause" if third else "BSD-2-Clause")
    if re.search(r"this software is provided ['‘]as-is['’]", flat):
        found.add("Zlib")
    if "this is free and unencumbered software" in flat:
        found.add("Unlicense")
    if "permission to use, copy, modify, and/or distribute this software" in flat:
        found.add("ISC" if "appear in all copies" in flat else "0BSD")
    if "unicode license" in flat:
        found.add("Unicode-3.0")
    if "sil open font license" in flat:
        found.add(FONT_LICENCE)
    return found


def alternatives(expression: str) -> list[list[str]]:
    """An SPDX expression as the licence sets it offers; `/` is the old form of OR."""
    tokens = re.findall(r"\(|\)|[^\s()/]+|/", expression)
    position = 0

    def peek() -> str:
        return tokens[position] if position < len(tokens) else ""

    def take() -> str:
        nonlocal position
        position += 1
        return tokens[position - 1]

    def either() -> list[list[str]]:
        result = both()
        while peek() in ("OR", "/"):
            take()
            result = result + both()
        return result

    def both() -> list[list[str]]:
        result = one()
        while peek() == "AND":
            take()
            right = one()
            result = [a + b for a in result for b in right]
        return result

    def one() -> list[list[str]]:
        token = take()
        if token == "(":
            result = either()
            take()
            return result
        if peek() == "WITH":
            take()
            token = f"{token} WITH {take()}"
        return [[token]]

    return either() if tokens else []


def copyright_lines(text: str) -> list[str]:
    lines = []
    for line in text.split("\n"):
        match = re.match(r"^[\s>#*/]*((?:portions )?(?:copyright\b|©).*)$", line, re.IGNORECASE)
        if not match:
            continue
        found = match.group(1).strip().rstrip("\\").strip()
        if re.search(r"\d{4}|\(c\)|©", found, re.IGNORECASE) and not re.search(
            r"yyyy|<year>|\[year\]", found, re.IGNORECASE
        ):
            lines.append(found)
    return lines


def licence_files(folder: Path) -> list[Path]:
    names = ("licen", "copying", "unlicense", "copyright", "notice")
    return sorted(
        (f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(names)),
        key=lambda f: f.name.lower(),
    )


def component(
    kind: str,
    name: str,
    version: str,
    expression: str | None,
    files: list[Path],
    authors: list[str],
    fallback: Path,
    allowed: tuple[str, ...] = ALLOWED,
) -> Component:
    """Chooses the licence a component is used under and collects its texts."""
    label = f"{name} {version}"
    if not expression:
        raise Refused(f"{label} has no licence")
    choices = [c for c in alternatives(expression) if all(i in allowed for i in c)]
    if not choices:
        raise Refused(f"{label}: '{expression}' is not on the allow list")
    choices.sort(key=lambda c: max(allowed.index(i) for i in c))
    if fallback.is_file():
        files = [*files, fallback]
    texts: dict[str, str] = {}
    by_file: list[tuple[set[str], str]] = []
    notices = []
    for file in files:
        text = read(file)
        if file.name.lower().startswith("notice") or "third-party" in file.name.lower():
            notices.append(text.strip())
            continue
        if file.name == "LICENSE.md" and name == "vite":
            # Vite's file goes on with the licences of code that stays in the build tool.
            text = text.split("# Licenses of bundled dependencies")[0]
        ids = classify(text)
        by_file.append((ids, text))
        for licence in ids:
            texts.setdefault(licence, text)
    for choice in choices:
        # An exception adds rights to Apache-2.0; its text is the Apache file.
        needed = [i.split(" WITH ")[0] for i in choice]
        if all(i in texts for i in needed):
            chosen = [text for ids, text in by_file if ids & set(needed)]
            lines = [line for text in chosen for line in copyright_lines(text)]
            if not lines:
                lines = [line for _, text in by_file for line in copyright_lines(text)]
            if not lines:
                people = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in authors)
                lines = [f"Copyright: the {name} authors" + (f" ({people})" if people else "")]
            return Component(
                kind,
                name,
                version,
                choice,
                list(dict.fromkeys(lines)),
                {i: texts[i] for i in needed},
                notices,
            )
    raise Refused(f"{label}: no licence text for '{expression}' was found")


def cargo_metadata(root: Path) -> list[dict]:
    """`cargo metadata` for each release platform, as the lock file pins it."""
    results = []
    for target in TARGETS:
        command = ["cargo", "metadata", "--format-version", "1", "--locked"]
        command += ["--filter-platform", target]
        command += ["--manifest-path", str(root / "server" / "Cargo.toml")]
        output = subprocess.run(command, capture_output=True, check=False)
        if output.returncode != 0:
            raise Refused(f"cargo metadata failed: {output.stderr.decode(errors='replace')}")
        results.append(json.loads(output.stdout))
    return results


def shipped_crates(metadata: list[dict]) -> list[dict]:
    """The crates built into the program: without dev and build dependencies and proc-macros."""
    found: dict[str, dict] = {}
    for one in metadata:
        packages = {p["id"]: p for p in one["packages"]}
        nodes = {n["id"]: n for n in one["resolve"]["nodes"]}
        todo, seen = [one["resolve"]["root"]], set()
        while todo:
            for dep in nodes[todo.pop()]["deps"]:
                package = packages[dep["pkg"]]
                if (
                    dep["pkg"] not in seen
                    and any(k["kind"] is None for k in dep["dep_kinds"])
                    and not any("proc-macro" in t["kind"] for t in package["targets"])
                ):
                    seen.add(dep["pkg"])
                    todo.append(dep["pkg"])
                    found[dep["pkg"]] = package
    return list(found.values())


def crates(root: Path, metadata: list[dict]) -> list[Component]:
    result = []
    for package in shipped_crates(metadata):
        folder = Path(package["manifest_path"]).parent
        result.append(
            component(
                "Rust crate",
                package["name"],
                package["version"],
                package.get("license"),
                licence_files(folder),
                package.get("authors") or [],
                root / "tools" / "licences" / f"{package['name']}.txt",
            )
        )
    return result


def npm_packages(root: Path) -> list[Component]:
    client = root / "client"
    lock = json.loads(read(client / "package-lock.json"))["packages"]
    result = []
    for name in json.loads(read(client / "bundled-packages.json")):
        locked = lock.get(f"node_modules/{name}")
        folder = client / "node_modules" / name
        if locked is None:
            raise Refused(f"{name} is not in client/package-lock.json")
        if not folder.is_dir():
            raise Refused(f"{name} is not installed; run `npm --prefix client ci`")
        manifest = folder / "package.json"
        if manifest.is_file() and json.loads(read(manifest))["version"] != locked["version"]:
            raise Refused(f"{name} is not the locked version; run `npm --prefix client ci`")
        result.append(
            component(
                "npm package",
                name,
                locked["version"],
                locked.get("license"),
                licence_files(folder),
                [],
                root / "tools" / "licences" / f"{name}.txt",
            )
        )
    return result


def font(root: Path) -> Component:
    return component(
        "Font",
        "Inter",
        "(variable, latin)",
        FONT_LICENCE,
        [root / "client" / "src" / "fonts" / "LICENSE.txt"],
        [],
        root / "tools" / "licences" / "Inter.txt",
        allowed=(FONT_LICENCE,),
    )


def licence_texts(licence: str, texts: list[str]) -> list[str]:
    """The text or texts to print for a licence, from the files of its components."""

    def body(text: str) -> str:
        if licence == "MIT":
            start = text.find("Permission is hereby granted")
            return "MIT License\n\n" + text[start:].strip()
        if licence == "Apache-2.0":
            return text.strip("\n")
        holders = set(copyright_lines(text))
        kept = [line for line in text.split("\n") if line.strip() not in holders]
        return "\n".join(kept).strip("\n")

    bodies = [body(t) for t in texts]
    key = Counter(" ".join(b.split()) for b in bodies)
    if licence in VARIANTS:
        return list({" ".join(b.split()): b for b in bodies}.values())
    common = key.most_common(1)[0][0]
    return [next(b for b in bodies if " ".join(b.split()) == common)]


def render(components: list[Component]) -> str:
    out = [
        "dmx-studio: third-party notices",
        "",
        "dmx-studio itself is under the MIT licence, see LICENSE. The program contains",
        "the third-party components listed below. Written by tools/third_party_licences.py;",
        "do not edit.",
        "",
        "SQLite, which the crate libsqlite3-sys builds into the program, is in the",
        "public domain (https://www.sqlite.org/copyright.html).",
        "",
        "Components",
        "==========",
    ]
    for c in components:
        out += ["", f"{c.name} {c.version}", f"  {c.kind}, used under {' and '.join(c.licences)}"]
        out += [f"  {line}" for line in c.copyrights]
    noted = [c for c in components if c.notices]
    if noted:
        out += ["", "Further notices", "==============="]
        for c in noted:
            for notice in c.notices:
                out += ["", f"--- {c.name} {c.version} ---", "", notice]
    out += ["", "Licence texts", "============="]
    used: dict[str, list[str]] = {}
    for c in components:
        for licence, text in c.texts.items():
            used.setdefault(licence, []).append(text)
    for licence in sorted(used):
        for text in licence_texts(licence, used[licence]):
            out += ["", f"--- {licence} ---", "", text]
    return "\n".join(line.rstrip() for line in "\n".join(out).split("\n")) + "\n"


def main(
    argv: list[str] | None = None,
    root: Path | None = None,
    metadata: list[dict] | None = None,
) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true", help="fail if the file is not current")
    args = parser.parse_args(argv)
    root = root or Path(__file__).resolve().parents[1]
    try:
        rust = crates(root, metadata if metadata is not None else cargo_metadata(root))
        rust.sort(key=lambda c: (c.name, c.version))
        text = render(rust + sorted(npm_packages(root), key=lambda c: c.name) + [font(root)])
    except (Refused, OSError) as error:
        print(f"third-party notices: {error}", file=sys.stderr)
        return 1
    target = root / OUTPUT
    if args.check:
        if target.is_file() and read(target) == text:
            return 0
        print(
            f"{OUTPUT} is not current; regenerate it with "
            "`python tools/third_party_licences.py` and commit it",
            file=sys.stderr,
        )
        return 1
    target.write_bytes(text.encode("utf-8"))
    print(f"wrote {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
