#!/usr/bin/env python3
"""Traceability checker for spec-driven development.

Reads specification items (STK, NEED, FR, NFR, US, TC, ADR, Q) from AsciiDoc
(or Markdown) files under docs/, reads `@req` markers from source and test files, and
checks that the chain stakeholder -> need -> requirement -> story/test/code
is complete and consistent.

`next` lists the open work per workflow phase (.sdd/workflow.toml) for an
orchestrating agent or a person.

Standard library only, Python 3.11+. Run `python tools/sdd_trace.py -h`.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter
from dataclasses import dataclass, field
from datetime import date
from graphlib import CycleError, TopologicalSorter
from pathlib import Path, PurePosixPath

# --------------------------------------------------------------------------
# Model
# --------------------------------------------------------------------------

PREFIXES = ("STK", "NEED", "FR", "NFR", "US", "TC", "ADR", "Q")
REQ_PREFIXES = ("FR", "NFR")
PROCESSES = ("minimal", "standard", "extended")
STATUSES = {"draft", "approved", "implemented", "obsolete"}
ADR_STATUSES = {"proposed", "accepted", "rejected", "deprecated", "superseded"}
Q_STATUSES = {"open", "answered", "obsolete"}
# ISO/IEC 25010:2023 product quality characteristics.
QUALITY = {
    "functional suitability",
    "performance efficiency",
    "compatibility",
    "interaction capability",
    "reliability",
    "security",
    "maintainability",
    "flexibility",
    "safety",
}

ID_RE = r"(?<![\w-])(?:{})-\d+".format("|".join(PREFIXES))
HEADING_RE = re.compile(rf"^(#{{1,6}}|={{1,6}})\s+({ID_RE})\b[\s:.\-]*(.*)$")
ANY_HEADING_RE = re.compile(r"^(#{1,6}|={1,6})\s")
FIELD_RE = re.compile(r"^\s*[-*]?\s*\**([A-Za-z ]+?)\**\s*::?\s*\**\s*(.*?)\s*$")
ATTR_RE = re.compile(r"^:([\w-]+):\s*(.*?)\s*$")
FIELDS = {"blocked by", "process", "status", "traces to", "quality", "priority", "owner", "approved by",
          "asked", "recommended", "answer", "answered by", "applied in"}
REF_RE = re.compile(ID_RE)
MARKER_RE = re.compile(rf"@req\s+((?:{ID_RE})(?:\s*,\s*{ID_RE})*)")
# Comments and verbatim blocks in Markdown and AsciiDoc; their content is ignored.
COMMENT_RES = (
    re.compile(r"<!--.*?-->", re.S),
    re.compile(r"^////+$.*?^////+$", re.S | re.M),
    re.compile(r"^//(?!/).*$", re.M),
)
FENCE_RES = (
    re.compile(r"^```.*?^```", re.S | re.M),
    re.compile(r"^----+$.*?^----+$", re.S | re.M),
    re.compile(r"^\.\.\.\.+$.*?^\.\.\.\.+$", re.S | re.M),
)
GWT_RE = re.compile(r"\bgiven\b.*\bwhen\b.*\bthen\b", re.I | re.S)
ANCHOR_LINE_RE = re.compile(r"^\[#[\w.-]+\]\s*$", re.M)
ADR_FILE_RE = re.compile(r"^(\d{4})-.+\.(adoc|md)$")
DOC_EXTS = ("adoc", "md")

SPEC_GLOBS = tuple(f"docs/spec/**/*.{e}" for e in DOC_EXTS) + tuple(f"docs/test-plan.{e}" for e in DOC_EXTS)
MATRIX = "docs/traceability.adoc"
STORY_INDEX = "docs/spec/stories/_index.adoc"
ADR_INDEX = "docs/decisions/_index.adoc"
ADR_DIR = "docs/decisions"
CODE_EXTS = {
    ".py", ".java", ".kt", ".cs", ".c", ".h", ".cc", ".cpp", ".cxx", ".hpp",
    ".hh", ".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".html", ".css",
    ".go", ".rs", ".svelte", ".feature", ".robot",
}


def _rel(path: Path, root: Path) -> PurePosixPath:
    """Path relative to the root with forward slashes on every platform."""
    return PurePosixPath(path.relative_to(root).as_posix())


def valid_signoff(value: str) -> bool:
    """Check the documented name and date format. Reviewers establish identity."""
    who, _, day = value.rpartition(",")
    if not re.search(r"\w", who) or "<" in who or ">" in who or who.strip().upper() in {"TBD", "TODO"}:
        return False
    try:
        return date.fromisoformat(day.strip()).isoformat() == day.strip()
    except ValueError:
        return False


@dataclass
class Item:
    id: str
    title: str
    path: PurePosixPath
    line: int
    fields: dict[str, str] = field(default_factory=dict)
    body: str = ""

    @property
    def prefix(self) -> str:
        return self.id.split("-", 1)[0]

    @property
    def status(self) -> str:
        return self.fields.get("status", "").strip().lower()

    @property
    def approved(self) -> bool:
        return self.status in {"approved", "implemented"} and valid_signoff(self.fields.get("approved by", ""))

    @property
    def process(self) -> str:
        return self.fields.get("process", "standard").strip().lower()

    @property
    def needs_story(self) -> bool:
        return self.process == "extended" or (self.prefix == "FR" and self.process != "minimal")

    @property
    def needs(self) -> set[str]:
        return {ref for ref in self.traces if ref.startswith("NEED-")}

    @property
    def blockers(self) -> list[str]:
        return REF_RE.findall(self.fields.get("blocked by", ""))

    @property
    def traces(self) -> list[str]:
        return REF_RE.findall(self.fields.get("traces to", ""))


@dataclass
class Marker:
    ids: list[str]
    path: PurePosixPath
    line: int
    is_test: bool


@dataclass
class Finding:
    level: str  # "error" | "warning"
    where: str
    message: str

    def __str__(self) -> str:
        return f"{self.level.upper():7} {self.where}: {self.message}"


# --------------------------------------------------------------------------
# Parsing
# --------------------------------------------------------------------------


def _strip(text: str) -> str:
    """Blank out comments and verbatim blocks but keep line numbers."""

    def blank(m: re.Match[str]) -> str:
        return re.sub(r"[^\n]", "", m.group(0))

    for rx in COMMENT_RES + FENCE_RES:
        text = rx.sub(blank, text)
    return text


def parse_markdown(path: Path, root: Path) -> list[Item]:
    lines = _strip(path.read_text(encoding="utf-8")).splitlines()
    items: list[Item] = []
    current: Item | None = None
    level = 0
    for no, line in enumerate(lines, 1):
        m = HEADING_RE.match(line)
        h = ANY_HEADING_RE.match(line)
        if m:
            current = Item(m.group(2), m.group(3).strip(), _rel(path, root), no)
            level = len(m.group(1))
            items.append(current)
            continue
        if h and current and len(h.group(1)) <= level:
            current = None
            continue
        if current is None:
            continue
        f = FIELD_RE.match(line)
        if f and f.group(1).strip().lower() in FIELDS:
            key = f.group(1).strip().lower()
            if key == "blocked by" and key in current.fields:
                current.fields[key] += ", " + f.group(2)
            else:
                current.fields[key] = f.group(2)
        else:
            current.body += line + "\n"
    for it in items:  # the anchor of the next item is not part of this one
        it.body = ANCHOR_LINE_RE.sub("", it.body)
    return items


def parse_adr(path: Path, root: Path) -> Item | None:
    m = ADR_FILE_RE.match(path.name)
    if not m:
        return None
    text = path.read_text(encoding="utf-8")
    item = Item(f"ADR-{m.group(1)}", "", _rel(path, root), 1)
    fm = re.match(r"^---\n(.*?)\n---\n", text, re.S)
    if fm:  # Markdown front matter
        for line in fm.group(1).splitlines():
            if ":" in line:
                k, v = line.split(":", 1)
                item.fields[k.strip().lower()] = v.strip().strip("\"'")
    for line in text.splitlines():  # AsciiDoc header attributes (:status: accepted)
        a = ATTR_RE.match(line)
        if a:
            item.fields.setdefault(a.group(1).lower(), a.group(2))
    title = re.search(r"^[#=]\s+(.+)$", text, re.M)
    item.title = title.group(1).strip() if title else path.stem
    for line in _strip(text).splitlines():
        f = FIELD_RE.match(line)
        if f and f.group(1).strip().lower() == "traces to":
            item.fields["traces to"] = f.group(2)
    return item


def scan_markers(root: Path, code_dirs: list[str], test_dirs: list[str]) -> list[Marker]:
    markers: list[Marker] = []
    for d, is_test in [(d, False) for d in code_dirs] + [(d, True) for d in test_dirs]:
        base = root / d
        if not base.is_dir():
            continue
        for p in sorted(base.rglob("*")):
            if not p.is_file() or p.suffix.lower() not in CODE_EXTS:
                continue
            try:
                text = p.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            for no, line in enumerate(text.splitlines(), 1):
                for m in MARKER_RE.finditer(line):
                    ids = REF_RE.findall(m.group(1))
                    markers.append(Marker(ids, _rel(p, root), no, is_test))
    return markers


@dataclass
class Model:
    items: dict[str, Item]
    markers: list[Marker]
    findings: list[Finding]
    risk_refs: set[str] = field(default_factory=set)
    design_refs: set[str] = field(default_factory=set)
    # dmx-studio: rules from WARN_ONLY_RULES listed in [checks] warn_only of the
    # workflow file report warnings instead of errors until old data is migrated.
    warn_only: set[str] = field(default_factory=set)


# Rules added by the SDD template 0.2.0 that a project can soften while it
# migrates existing data. Older rules stay errors.
WARN_ONLY_RULES = {
    "obsolete-parent",  # an active item traces to an obsolete parent
    "obsolete-marker",  # a test marker, or a marker on a story, names an obsolete item
    "signoff-format",  # 'Answered by' is present but not '<name>, <YYYY-MM-DD>'
}


def architecture_refs(path: Path) -> tuple[set[str], set[str]]:
    """Collect live requirement links in the template's arc42 sections for extended work."""
    risks: set[str] = set()
    design: set[str] = set()
    if not path.exists():
        return risks, design
    section = ""
    for line in _strip(path.read_text(encoding="utf-8")).splitlines():
        if line.startswith("== "):
            section = line[3:].strip().lower()
        refs = re.findall(r"(?<!\\)<<(N?FR-\d+)(?:,[^>]*)?>>", re.sub(r"`[^`]*`", "", line))
        if section == "risks and technical debt":
            risks.update(refs)
        elif section and section != "glossary":
            design.update(refs)
    return risks, design


def dependency_errors(items: dict[str, Item]) -> list[Finding]:
    """Scheduling links are independent of normative trace links."""
    graph = TopologicalSorter()
    errors = []
    for item in items.values():
        if "blocked by" not in item.fields or item.status == "obsolete":
            continue
        where = f"{item.path}:{item.line} {item.id}"
        refs = item.fields["blocked by"].split(",")
        if item.prefix != "US" or not all(re.fullmatch(r"(?:US-\d+|<<US-\d+>>)", r.strip()) for r in refs):
            errors.append(Finding("error", where, "Blocked by requires a story and comma-separated US IDs"))
            continue
        for ref in item.blockers:
            if ref not in items or items[ref].status == "obsolete":
                errors.append(Finding("error", where, f"unknown or obsolete blocker {ref}"))
            elif item.status == "implemented" and items[ref].status != "implemented":
                errors.append(Finding("error", where, f"implemented before blocker {ref}"))
            graph.add(item.id, ref)
    try:
        graph.prepare()
    except CycleError as exc:
        errors.append(Finding("error", "stories", "Blocked by cycle: " + " -> ".join(exc.args[1])))
    return errors


def pending(model: Model, stories: list[Item]) -> list[str]:
    return sorted({ref for story in stories for ref in story.blockers
                   if ref not in model.items or model.items[ref].status != "implemented"}, key=_sort_key)


def load(root: Path, code_dirs: list[str], test_dirs: list[str]) -> Model:
    findings: list[Finding] = []
    items: dict[str, Item] = {}
    files: list[Path] = []
    for g in SPEC_GLOBS:
        files.extend(sorted(root.glob(g)))
    parsed: list[Item] = []
    for f in dict.fromkeys(files):
        parsed.extend(parse_markdown(f, root))
    adr_dir = root / ADR_DIR
    if adr_dir.is_dir():
        for f in sorted(p for e in DOC_EXTS for p in adr_dir.glob(f"*.{e}")):
            adr = parse_adr(f, root)
            if adr:
                parsed.append(adr)
    for it in parsed:
        if it.id in items:
            other = items[it.id]
            findings.append(Finding("error", f"{it.path}:{it.line}",
                                    f"duplicate ID {it.id} (first at {other.path}:{other.line})"))
            continue
        items[it.id] = it
    findings.extend(dependency_errors(items))
    model = Model(items, scan_markers(root, code_dirs, test_dirs), findings)
    model.warn_only = set(load_config(root).get("checks", {}).get("warn_only", [])) & WARN_ONLY_RULES
    if any(i.process == "extended" for i in items.values()):
        model.risk_refs, model.design_refs = architecture_refs(root / "docs/architecture.adoc")
    return model


# --------------------------------------------------------------------------
# Checks
# --------------------------------------------------------------------------


def check(model: Model) -> list[Finding]:
    out = list(model.findings)
    items = model.items

    def err(it: Item, msg: str) -> None:
        out.append(Finding("error", f"{it.path}:{it.line} {it.id}", msg))

    def warn(it: Item, msg: str) -> None:
        out.append(Finding("warning", f"{it.path}:{it.line} {it.id}", msg))

    def active(i: Item) -> bool:
        return i.status != "obsolete"

    def level(rule: str) -> str:
        return "warning" if rule in model.warn_only else "error"

    # Decisions and questions can retain historical links. Operational
    # links need live parents, even if a second parent is still active.
    parents = {"NEED": ("STK",), "FR": ("NEED",), "NFR": ("NEED",),
               "US": REQ_PREFIXES, "TC": REQ_PREFIXES + ("US",)}
    derived: dict[str, set[str]] = {k: set() for k in items}
    for it in items.values():
        for ref in it.traces:
            if ref not in items:
                err(it, f"traces to unknown ID {ref}")
                continue
            if active(it) and items[ref].prefix in parents.get(it.prefix, ()) and not active(items[ref]):
                out.append(Finding(level("obsolete-parent"), f"{it.path}:{it.line} {it.id}",
                                   f"traces to obsolete {ref}"))
            derived[ref].add(it.id)

    tested = _tested(model)
    coded = {r for m in model.markers if not m.is_test for r in m.ids}
    for mk in model.markers:
        for ref in mk.ids:
            where = f"{mk.path}:{mk.line}"
            if ref not in items:
                out.append(Finding("error", where, f"@req references unknown ID {ref}"))
                continue
            target = items[ref]
            if target.prefix in REQ_PREFIXES + ("US",) and not active(target):
                # Code on an obsolete requirement was an error before 0.2.0 and stays one.
                rule = "error" if not mk.is_test and target.prefix in REQ_PREFIXES else level("obsolete-marker")
                out.append(Finding(rule, where, f"@req references obsolete {ref}"))
            elif not mk.is_test and target.prefix in REQ_PREFIXES and target.status == "draft":
                out.append(Finding("error", where,
                                   f"code implements {ref} which is '{target.status}' (needs approval first)"))

    for it in items.values():
        p, refs = it.prefix, it.traces
        if p in REQ_PREFIXES + ("NEED",) and it.status and it.status not in STATUSES:
            err(it, f"unknown status '{it.status}' (use {', '.join(sorted(STATUSES))})")
        if p == "Q" and it.status not in Q_STATUSES:
            err(it, f"unknown or missing question status '{it.status}' (use {', '.join(sorted(Q_STATUSES))})")
        if p == "ADR" and it.status and it.status not in ADR_STATUSES:
            err(it, f"unknown ADR status '{it.status}' (use {', '.join(sorted(ADR_STATUSES))})")
        if not active(it):
            continue
        if p == "NEED":
            if not any(r.startswith("STK-") for r in refs):
                err(it, "must trace to at least one stakeholder (STK)")
            if not any(items[d].prefix in REQ_PREFIXES and active(items[d]) for d in derived[it.id]):
                warn(it, "no requirement (FR/NFR) derives from this need yet")
        elif p in REQ_PREFIXES:
            if not it.status:
                err(it, "missing Status")
            if not any(r.startswith("NEED-") for r in refs):
                err(it, "must trace to at least one need (NEED)")
            if it.status in {"approved", "implemented"} and it.id not in tested:
                err(it, f"is '{it.status}' but has no test (@req in tests or an active TC)")
            if it.status == "implemented" and it.id not in coded:
                warn(it, "is 'implemented' but no @req marker in code")
            if p == "NFR":
                q = it.fields.get("quality", "").strip().lower()
                if q not in QUALITY:
                    warn(it, "Quality should name an ISO/IEC 25010 characteristic")
        elif p == "US":
            if not any(r.split("-")[0] in REQ_PREFIXES for r in refs):
                err(it, "must trace to at least one requirement (FR/NFR)")
        elif p == "Q":
            if not refs:
                err(it, "must trace to the item(s) it is about")
            applied = REF_RE.findall(it.fields.get("applied in", ""))
            for ref in applied:
                if ref not in items:
                    err(it, f"applied in unknown ID {ref}")
            if it.status == "answered":
                if not it.fields.get("answer", "").strip():
                    err(it, "is 'answered' but has no Answer")
                who = it.fields.get("answered by", "")
                if not valid_signoff(who):
                    out.append(Finding("error" if not who.strip() else level("signoff-format"),
                                       f"{it.path}:{it.line} {it.id}",
                                       "is 'answered' but needs a valid 'Answered by' (name, YYYY-MM-DD)"))
                if not applied:
                    err(it, "is 'answered' but has no 'Applied in' (the FR/NFR/US/ADR that holds the answer)")
        elif p == "TC" and not any(r.split("-")[0] in REQ_PREFIXES + ("US",) for r in refs):
            err(it, "must trace to a requirement or story (FR/NFR/US)")
    return out


# --------------------------------------------------------------------------
# Outputs
# --------------------------------------------------------------------------


def _sort_key(i: str) -> tuple[int, int]:
    p, n = i.split("-", 1)
    return (PREFIXES.index(p), int(n))


def matrix(model: Model) -> str:
    """Traceability matrix as AsciiDoc; IDs become cross references."""
    items = model.items
    derived: dict[str, list[str]] = {k: [] for k in items}
    for it in items.values():
        for ref in it.traces:
            if ref in derived:
                derived[ref].append(it.id)
    tests: dict[str, set[str]] = {k: set() for k in items}
    code: dict[str, set[str]] = {k: set() for k in items}
    for mk in model.markers:
        for ref in mk.ids:
            if ref in items:
                (tests if mk.is_test else code)[ref].add(str(mk.path))

    def link(ident: str) -> str:
        suffix = " (obsolete)" if ident in items and items[ident].status == "obsolete" else ""
        return f"<<{ident},{ident}>>{suffix}"

    def ids(xs: list[str], prefix: tuple[str, ...]) -> str:
        sel = sorted({x for x in xs if x.split("-")[0] in prefix}, key=_sort_key)
        return ", ".join(link(x) for x in sel) or "–"

    def current_reqs(xs: list[str]) -> str:
        # A need can derive over a hundred requirements; with the obsolete ones
        # the cell exceeds a PDF page, so they are only counted here.
        old = {x for x in xs if x.split("-")[0] in REQ_PREFIXES and items[x].status == "obsolete"}
        cell = ids([x for x in xs if x not in old], REQ_PREFIXES)
        return f"{cell} (+{len(old)} obsolete)" if old else cell

    def paths(xs: list[str]) -> str:
        return " +\n".join(f"`+{x}+`" for x in xs) or "–"

    lines = [
        "= Traceability matrix",
        "",
        "// Generated by `python tools/sdd_trace.py matrix`. Do not edit by hand.",
        "",
        "== Needs",
        "",
        '[cols="1,3,2,3",options="header"]',
        "|===",
        "|Need |Title |Stakeholders |Requirements",
    ]
    for i in sorted((k for k in items if k.startswith("NEED-")), key=_sort_key):
        it = items[i]
        lines.append(f"|<<{i},{i}>> |{it.title} |{ids(it.traces, ('STK',))} |{current_reqs(derived[i])}")
    lines += [
        "|===",
        "",
        "== Requirements",
        "",
        '[cols="1,3,1,1,1,1,3,3",options="header"]',
        "|===",
        "|Requirement |Title |Status |Needs |Stories |Decisions |Tests |Code",
    ]
    for i in sorted((k for k in items if k.split("-")[0] in REQ_PREFIXES), key=_sort_key):
        it = items[i]
        tcs = sorted((d for d in derived[i] if d.startswith("TC-")), key=_sort_key)
        verif = " +\n".join([link(x) for x in tcs] + [f"`+{x}+`" for x in sorted(tests[i])]) or "–"
        lines.append(
            f"|<<{i},{i}>> |{it.title} |{it.status or '–'} |{ids(it.traces, ('NEED',))} "
            f"|{ids(derived[i], ('US',))} |{ids(derived[i], ('ADR',))} "
            f"|{verif} |{paths(sorted(code[i]))}"
        )
    lines.append("|===")
    qs = sorted((k for k in items if k.startswith("Q-")), key=_sort_key)
    if qs:
        lines += [
            "",
            "== Questions",
            "",
            '[cols="1,3,1,2,2,2",options="header"]',
            "|===",
            "|Question |Title |Status |About |Applied in |Answered by",
        ]
        for i in qs:
            it = items[i]
            lines.append(
                f"|<<{i},{i}>> |{it.title} |{it.status or '–'} |{ids(it.traces, PREFIXES)} "
                f"|{ids(REF_RE.findall(it.fields.get('applied in', '')), PREFIXES)} "
                f"|{it.fields.get('answered by', '') or '–'}"
            )
        lines.append("|===")
    return "\n".join(lines) + "\n"


def story_index(root: Path) -> str:
    """Include list for all story files, so docs/index.adoc can render them."""
    d = root / "docs" / "spec" / "stories"
    files = sorted(p.name for p in d.glob("US-*.adoc")) if d.is_dir() else []
    lines = [
        "// Generated by `python tools/sdd_trace.py matrix`. Do not edit by hand.",
        "[#user-stories]",
        "= User stories",
        "",
    ]
    lines += [f"include::{f}[leveloffset=+1]\n" for f in files] or ["_No user stories yet._", ""]
    return "\n".join(lines)


def adr_index(root: Path) -> str:
    """Include list for all ADR files."""
    d = root / ADR_DIR
    files = sorted(p.name for p in d.glob("*.adoc") if ADR_FILE_RE.match(p.name)) if d.is_dir() else []
    lines = [
        "// Generated by `python tools/sdd_trace.py matrix`. Do not edit by hand.",
        "[#decisions]",
        "= Architecture decisions",
        "",
    ]
    lines += [f"include::{f}[leveloffset=+1]\n" for f in files] or ["_No decisions yet._", ""]
    return "\n".join(lines)


def generated(model: Model, root: Path) -> dict[str, str]:
    return {MATRIX: matrix(model), STORY_INDEX: story_index(root), ADR_INDEX: adr_index(root)}


def next_id(model: Model, prefix: str) -> str:
    nums = [int(k.split("-")[1]) for k in model.items if k.startswith(prefix + "-")]
    width = 4 if prefix == "ADR" else 3
    return f"{prefix}-{(max(nums) + 1 if nums else 1):0{width}d}"


def impact(model: Model, ident: str) -> str:
    """Everything that depends on an item, transitively: items, tests, code."""
    if ident not in model.items:
        return f"{ident}: not found"
    seen: set[str] = set()
    todo = [ident]
    while todo:
        cur = todo.pop()
        for o in model.items.values():
            if (cur in o.traces or cur in o.blockers) and o.id not in seen and o.id != ident:
                seen.add(o.id)
                todo.append(o.id)
    affected = sorted(seen, key=_sort_key)
    ids = {ident, *seen}
    tests = sorted({str(m.path) for m in model.markers if m.is_test and ids & set(m.ids)})
    code = sorted({str(m.path) for m in model.markers if not m.is_test and ids & set(m.ids)})
    out = [f"impact of {ident}: {model.items[ident].title}"]
    for p in PREFIXES:
        sel = [i for i in affected if i.startswith(p + "-")]
        if sel:
            listed = ", ".join(f"{i} ({model.items[i].status or '-'})" for i in sel)
            out.append(f"  {p:5} {listed}")
    out.append(f"  tests {', '.join(tests) or '-'}")
    out.append(f"  code  {', '.join(code) or '-'}")
    return "\n".join(out)


def listing(model: Model, prefix: str | None, status: str | None) -> str:
    """One line per item: ID, status, title. Cheaper than reading spec files."""
    sel = [i for i in model.items.values() if (not prefix or i.prefix == prefix)
           and (not status or i.status == status.lower())]
    def title(i: Item) -> str:
        return i.title.split(": ", 1)[1] if i.title.startswith(i.id + ":") else i.title

    return "\n".join(f"{i.id:9} {i.status or '-':12} {title(i)}" for i in sorted(sel, key=lambda i: _sort_key(i.id)))


def show(model: Model, ident: str, brief: bool = False) -> str:
    it = model.items.get(ident)
    if not it:
        return f"{ident}: not found"
    if brief:
        down = sorted((o.id for o in model.items.values() if ident in o.traces), key=_sort_key)
        files = sorted({f"{m.path}" for m in model.markers if ident in m.ids})
        text = " ".join(it.body.split())
        text = text if len(text) <= 200 else text[:197] + "..."
        mode = f", {it.process}" if it.prefix in REQ_PREFIXES else ""
        parts = [f"{it.id} [{it.status or '-'}{mode}] {it.title}", f"up: {', '.join(it.traces) or '-'}",
                 f"down: {', '.join(down) or '-'}", f"files: {', '.join(files) or '-'}"]
        if it.blockers:
            parts.append("blocked by: " + ", ".join(it.blockers))
        return " | ".join(parts) + (f"\n  {text}" if text else "")
    out = [f"{it.id}: {it.title}  ({it.path}:{it.line})"]
    out += [f"  {k}: {v}" for k, v in it.fields.items()]
    body = it.body.strip()
    if body:
        out.append("  " + body.replace("\n", "\n  "))
    down = sorted((o.id for o in model.items.values() if ident in o.traces), key=_sort_key)
    if down:
        out.append(f"  derived: {', '.join(down)}")
    refs = [f"{m.path}:{m.line}" for m in model.markers if ident in m.ids]
    if refs:
        out.append(f"  markers: {', '.join(refs)}")
    return "\n".join(out)


WORKFLOW = ".sdd/workflow.toml"
TIERS = ("light", "standard", "strong")  # model tiers, cheapest first (ADR-0081)
BY_TASK = "by-task"  # the orchestrator picks the tier for each task


MODEL_PROFILES = ("economy", "balanced", "quality")


def model_profile(cfg: dict) -> str:
    policy = cfg.get("model_policy", {})
    if not isinstance(policy, dict) or policy.get("profile", "balanced") not in MODEL_PROFILES:
        raise ValueError(f"model_policy.profile must be one of {MODEL_PROFILES}")
    return policy.get("profile", "balanced")


def model_tier(cfg: dict, skill: str, *, risk: str = "normal", role: bool = False) -> str:
    """Resolve the minimum safe tier. A static role cannot assert isolation."""
    profile = model_profile(cfg)
    base = cfg.get("roles" if role else "skills", {}).get(skill, "")
    if not base:
        return ""
    if profile == "quality" or risk == "critical":
        return "strong"
    if skill in {"sdd-stakeholders", "sdd-requirements", "sdd-clarify", "sdd-risk",
                 "sdd-architecture", "sdd-change", "sdd-decision", "sdd-review", "sdd-orchestrate",
                 "reviewer", "architect", "specifier"}:
        return "strong"
    if skill in ("sdd-tests", "tester") and profile == "balanced":
        return "strong"
    floor = "standard"
    if profile == "economy" and (skill in {"sdd-init", "sdd-verify", "sdd-status"}
                                 or (risk == "isolated" and skill in {"sdd-implement", "sdd-bugfix"})):
        floor = "light"
    return floor if base == BY_TASK else max(base, floor, key=TIERS.index)


def open_questions(model: Model) -> dict[str, list[str]]:
    """Open questions (Q items with Status open) per item ID they are about."""
    out: dict[str, list[str]] = {}
    for q in sorted((i for i in model.items.values() if i.prefix == "Q" and i.status == "open"),
                    key=lambda i: _sort_key(i.id)):
        for ref in q.traces:
            out.setdefault(ref, []).append(q.id)
    return out


def _open_work(model: Model, root: Path) -> dict[str, list[str] | None]:
    """Open work per phase id: None = nothing to do, [] = the whole phase, else item IDs."""
    items = [i for i in model.items.values() if i.status != "obsolete"]
    derived: dict[str, set[str]] = {i.id: set() for i in items}
    for it in items:
        for ref in it.traces:
            derived.setdefault(ref, set()).add(it.id)
    tested = _tested(model)
    coded = {r for m in model.markers if not m.is_test for r in m.ids}
    asked = set(open_questions(model))
    reqs = [i for i in items if i.prefix in REQ_PREFIXES]

    def of(prefix: str) -> list[Item]:
        return [i for i in items if i.prefix == prefix]

    def derives(it: Item, prefixes: tuple[str, ...]) -> bool:
        return any(d.split("-")[0] in prefixes for d in derived.get(it.id, ()))

    def ids(sel: list[Item]) -> list[str] | None:
        return sorted((i.id for i in sel), key=_sort_key) or None

    story_refs = {ref for story in of("US") for ref in story.traces}
    covered = {ref for story in of("US") if GWT_RE.search(story.body) for ref in story.traces}
    extended = [r for r in reqs if r.process == "extended"]
    blocked = asked | {ref for story in of("US") if story.id in asked for ref in story.traces}
    approved_needs = {n.id for n in of("NEED") if n.approved and n.id not in asked}
    verify = [r for r in reqs if r.status in {"approved", "implemented"} and r.id in tested
              and (r.id in coded or r.status == "implemented")
              and any(c.ok is False for c in doneness(model, root, r.id, generated_files=False))]
    for story in of("US"):
        linked = [ref for ref in story.traces if ref.split("-")[0] in REQ_PREFIXES]
        if story.status != "implemented" and not pending(model, [story]) and linked and all(
            ref in model.items and model.items[ref].status == "implemented" for ref in linked
        ):
            verify.append(story)
    return {
        "init": [] if not (root / ".sdd" / "profile").exists() else None,
        "stakeholders": [] if not of("STK") or not of("NEED") else None,
        "approve-needs": ids([n for n in of("NEED") if n.status in {"", "draft"} and n.id not in asked]),
        "requirements": ids([n for n in of("NEED") if n.id in approved_needs and not derives(n, REQ_PREFIXES)]),
        "clarify": [f"{q.id} ({', '.join(q.traces) or '-'})" for q in of("Q") if q.status == "open"] or None,
        "stories": ids([r for r in reqs if r.id not in covered
                        and (r.needs_story or (r.prefix == "FR" and r.id in story_refs))
                        and (r.status in {"draft", "approved"} or r.process == "extended")]),
        "risk": ids([r for r in extended if r.id not in model.risk_refs]),
        "architecture": ids([r for r in extended if r.id not in model.design_refs]),
        "tests": ids([r for r in reqs if r.status in {"draft", "approved"} and r.id not in tested]),
        "approve-requirements": ids([r for r in reqs if r.status in {"", "draft"} and r.id in tested
                                     and r.id not in blocked and r.process in PROCESSES
                                     and r.needs and r.needs <= approved_needs]),
        "accept-decisions": ids([a for a in of("ADR") if a.status == "proposed"]),
        # next_steps checks readiness for the unit that would actually be assigned.
        "implement": ids([r for r in reqs if r.status == "approved" and r.id in tested and r.id not in coded]),
        "verify": ids(verify),
    }


@dataclass
class Criterion:
    id: str
    ok: bool | None  # None: manual, a person or a skill has to judge it
    text: str

    def __str__(self) -> str:
        mark = "manual" if self.ok is None else "ok" if self.ok else "FAIL"
        return f"{mark:7}{self.id}: {self.text}"


def _miss(label: str, ids: list[str]) -> str:
    return f" - {label} {', '.join(ids)}" if ids else ""


def scope(model: Model, ident: str) -> tuple[list[Item], list[Item]]:
    """Stories and requirements covered by a story or requirement ID."""
    items = model.items
    it = items[ident]
    if it.status == "obsolete":
        raise ValueError(f"{ident}: obsolete, check the replacement instead")
    active = [i for i in items.values() if i.status != "obsolete"]
    if it.prefix == "US":
        return [it], [items[r] for r in it.traces if r in items and items[r].prefix in REQ_PREFIXES]
    if it.prefix in REQ_PREFIXES:
        return [i for i in active if i.prefix == "US" and ident in i.traces], [it]
    raise ValueError(f"{ident}: give a story (US) or requirement (FR/NFR)")


def _tested(model: Model) -> set[str]:
    out = {r for m in model.markers if m.is_test for r in m.ids}
    return out | {r for i in model.items.values() if i.prefix == "TC" and i.status != "obsolete" for r in i.traces}


def review_criterion(model: Model, reqs: list[Item], ident: str, reminder: str) -> Criterion:
    """Check links automatically. A person or skill still reviews their content."""
    extended = [r.id for r in reqs if r.process == "extended"]
    gaps = [f"{label} for {r}" for label, links in (("risk", model.risk_refs), ("design", model.design_refs))
            for r in extended if r not in links]
    if gaps:
        return Criterion(ident, False, "missing links in docs/architecture.adoc: " + ", ".join(gaps))
    if extended:
        reminder = "review risks and architecture for " + ", ".join(extended) + " against the change"
    return Criterion(ident, None, reminder)


def readiness(model: Model, ident: str) -> list[Criterion]:
    """Definition of ready (docs/constitution.adoc), automatic criteria plus manual reminders."""
    stories, reqs = scope(model, ident)
    ids = {i.id for i in stories + reqs}
    names = ", ".join(sorted(ids, key=_sort_key))
    needs = {i.id for i in model.items.values() if i.prefix == "NEED" and i.approved}
    ids.update(t for r in reqs for t in r.needs)
    bad1 = [r.id for r in reqs if not r.approved or r.process not in PROCESSES
            or not r.needs or not r.needs <= needs]
    if model.items[ident].prefix == "US":
        bad1.extend(ref for ref in model.items[ident].traces
                    if ref.split("-")[0] in REQ_PREFIXES and ref not in model.items)
    open_q = open_questions(model)
    asked = sorted({q for i in ids for q in open_q.get(i, [])}, key=_sort_key)
    covered = {ref for story in stories if GWT_RE.search(story.body) for ref in story.traces}
    waiting = pending(model, stories)
    bad3 = [r.id for r in reqs if (r.needs_story or (stories and r.prefix == "FR")) and r.id not in covered]
    tested = _tested(model)
    bad4 = [r.id for r in reqs if r.id not in tested]
    return [
        Criterion("DOR-1", bool(reqs) and not bad1,
                  "requirements approved with 'Approved by' and traced to approved needs"
                  + (f" - missing for {', '.join(bad1)}" if bad1 else "" if reqs else " - no requirement in scope")),
        Criterion("DOR-2", not asked, "no open questions" + (f" - open: {', '.join(asked)}" if asked else "")),
        Criterion("DOR-3", not bad3 and not waiting and not model.findings,
                  "Given/When/Then for required stories and linked FRs" + _miss("blocked by", waiting)
                  + (" - invalid specification: run sdd_trace.py check" if model.findings else "")
                  + (f" - missing for {', '.join(bad3)}" if bad3 else "")),
        Criterion("DOR-4", not bad4, "@req tests or active manual cases exist" + _miss("missing for", bad4)),
        Criterion("DOR-5", None, f"new tests for {names} fail for the missing behaviour (run the tests)"),
        review_criterion(model, reqs, "DOR-6", "assess risks and architecture for relevant changes"),
    ]


def stale_files(model: Model, root: Path) -> list[str]:
    return [rel for rel, text in generated(model, root).items()
            if not (root / rel).exists() or (root / rel).read_text(encoding="utf-8") != text]


def doneness(model: Model, root: Path, ident: str, generated_files: bool = True,
             *, stale: list[str] | None = None) -> list[Criterion]:
    """Definition of done (docs/constitution.adoc), automatic criteria plus manual reminders."""
    stories, reqs = scope(model, ident)
    ids = {i.id for i in stories + reqs}
    tested = _tested(model)
    coded = {r for m in model.markers if not m.is_test for r in m.ids}
    bad1 = [r.id for r in reqs if r.id not in tested]
    bad2 = [r.id for r in reqs if r.prefix == "FR" and r.id not in coded]
    own = stories + reqs if model.items[ident].prefix == "US" else reqs  # a story may cover more requirements
    bad3 = [i.id for i in own if i.status != "implemented"]
    covered = {ref for story in stories if GWT_RE.search(story.body) for ref in story.traces}
    missing_story = [r.id for r in reqs if r.process == "extended" and r.id not in covered]
    log = root / "CHANGELOG.adoc"
    text = log.read_text(encoding="utf-8") if log.exists() else ""
    in_log = any(re.search(rf"(?<![\w-]){re.escape(i)}(?!\d)", text) for i in ids)
    adrs = [a.id for a in model.items.values() if a.prefix == "ADR" and a.status == "proposed"
            and ids & set(a.traces)]
    out = [
        Criterion("DOD-1", not bad1, "@req tests or active manual cases exist (--code runs automated tests)"
                  + (f" - missing for {', '.join(bad1)}" if bad1 else "")),
        Criterion("DOD-2", not bad2, "@req in code for every FR" + _miss("missing for", bad2)),
        Criterion("DOD-3", not bad3 and not missing_story and not model.findings,
                  "status implemented" + _miss("not yet:", bad3)
                  + (" - invalid specification: run sdd_trace.py check" if model.findings else "")
                  + _miss("missing extended story for", missing_story)),
        Criterion("DOD-4", in_log, "CHANGELOG.adoc names the story or a requirement"),
    ]
    if generated_files:
        if stale is None:
            stale = stale_files(model, root)
        out.append(Criterion("DOD-5", not stale, "generated files current" + _miss("stale:", stale)))
    out += [
        Criterion("DOD-6", not adrs, "no related ADR still proposed" + _miss("proposed:", adrs)),
        review_criterion(model, reqs, "DOD-7", "architecture and ADRs describe the design as built"),
    ]
    return out


def load_config(root: Path) -> dict:
    """Whole workflow file: phases, model tiers per skill and role, model names per tool."""
    path = root / WORKFLOW
    if not path.exists():
        return {}
    import tomllib

    return tomllib.loads(path.read_text(encoding="utf-8"))


def load_workflow(root: Path) -> list[dict]:
    if (root / WORKFLOW).exists():
        return load_config(root).get("phase", [])
    order = ["init", "stakeholders", "approve-needs", "requirements", "clarify", "stories", "risk", "architecture",
             "tests", "approve-requirements", "accept-decisions", "implement", "verify"]
    return [{"id": i, "actor": "human" if i.startswith(("approve", "accept")) else "agent",
             "skill": "" if i.startswith(("approve", "accept")) else f"sdd-{i}"} for i in order]


def next_steps(model: Model, root: Path) -> list[dict]:
    """Open work in workflow order; parallel phases are grouped by user story."""
    work = _open_work(model, root)
    stories: dict[str, list[str]] = {}
    for it in model.items.values():
        if it.prefix == "US" and it.status != "obsolete":
            for ref in it.traces:
                stories.setdefault(ref, []).append(it.id)
    steps = []
    reserved: set[str] = set()
    cfg = load_config(root)
    for ph in load_workflow(root):
        todo = work.get(ph.get("id", ""))
        if todo is None:
            continue
        choices = {i: stories.get(i, [i]) for i in todo}
        if ph["id"] in {"tests", "implement"}:
            # A shared requirement can have a blocked story and a ready one.
            candidates = {unit for options in choices.values() for unit in options}
            if model.findings:
                continue
            if ph["id"] == "tests":
                ready = {u for u in candidates if not pending(model, [model.items[u]])}
            else:
                ready = {u for u in candidates if all(c.ok is not False for c in readiness(model, u))}
            # Each worker reads the whole story, even if only one member is open.
            # Reserve that scope across both phases for this scheduling pass.
            selected = set()
            for unit in sorted(ready, key=_sort_key):
                story = model.items[unit]
                members = {r for r in story.traces if r.startswith(("FR-", "NFR-"))} if story.prefix == "US" else {unit}
                if members.isdisjoint(reserved):
                    selected.add(unit)
                    reserved.update(members)
            choices = {i: [unit for unit in options if unit in selected] for i, options in choices.items()}
            todo = [i for i in todo if choices[i]]
            if not todo:
                continue
        step = {k: ph.get(k, "") for k in ("id", "actor", "skill", "role", "action")}

        step["items"] = todo
        processes = {i: model.items[i].process for i in todo
                     if i in model.items and model.items[i].prefix in REQ_PREFIXES}
        risk = "critical" if "extended" in processes.values() else "normal"
        step["tier"] = model_tier(cfg, step["skill"], risk=risk)
        if processes:
            step["process"] = processes
        if ph.get("parallel"):
            units: dict[str, list[str]] = {}
            for i in todo:
                units.setdefault(min(choices[i], key=_sort_key), []).append(i)
            step["units"] = units
        steps.append(step)
    return steps


def summary(model: Model) -> dict:
    """Live trace counts. Test markers and active manual evidence do not imply passing tests."""
    active = [i for i in model.items.values() if i.status != "obsolete"]
    reqs = [i for i in active if i.prefix in REQ_PREFIXES]
    ids = {i.id for i in reqs}
    covered = {n for i in reqs for n in i.needs}
    coded = {ref for m in model.markers if not m.is_test for ref in m.ids}
    questions = open_questions(model)
    blocked = {i.id for i in reqs if i.id in questions or i.needs.intersection(questions)}
    for story in active:
        if story.prefix == "US" and story.id in questions:
            blocked.update(ids.intersection(story.traces))
    return {
        "requirements_blocked_by_questions": len(blocked),
        "needs": Counter(i.status or "unset" for i in active if i.prefix == "NEED"),
        "requirements": Counter(i.status or "unset" for i in reqs),
        "stories": Counter(i.status or "unset" for i in active if i.prefix == "US"),
        "without_test": len(ids - _tested(model)),
        "without_code": len(ids - coded),
        "needs_without_requirements": sum(i.prefix == "NEED" and i.id not in covered for i in active),
        "open_questions": sum(i.prefix == "Q" and i.status == "open" for i in active),
        "proposed_decisions": sum(i.prefix == "ADR" and i.status == "proposed" for i in active),
    }


def window(steps: list[dict], limit: int) -> list[dict]:
    """Bound agent work globally, preserving all gates and indivisible stories."""
    if limit < 1:
        raise ValueError("limit must be positive")
    result = []
    remaining = 0
    last = None
    for step in steps:
        if step["actor"] == "human":
            result.append(step)
            continue
        units = step.get("units")
        size = len(units or step["items"]) or 1
        take = min(limit, size)
        remaining += size - take
        if not take:
            continue
        limit -= take
        last = step.copy()
        if units:
            last["units"] = dict(list(units.items())[:take])
            last["items"] = [i for members in last["units"].values() for i in members]
        else:
            last["items"] = step["items"][:take]
        if "process" in step:
            last["process"] = {i: step["process"][i] for i in last["items"] if i in step["process"]}
        result.append(last)
    if remaining:
        last["remaining"] = remaining
    return result


def format_steps(steps: list[dict]) -> str:
    if not steps:
        return "no open work detected; next: sdd-risk / sdd-architecture for new stories, sdd-review, sdd-release"
    out = []
    for n, s in enumerate(steps, 1):
        tier = f", {s['tier']}" if s.get("tier") else ""
        who = "HUMAN GATE" if s["actor"] == "human" else f"{s['skill']} ({s['role'] or 'agent'}{tier})"
        out.append(f"{n}. {s['id']}: {who} - {s['action']}".rstrip(" -"))
        if s.get("units"):
            parallel = len(s["units"]) > 1
            for key, members in s["units"].items():
                label = f"parallel {key}: " if parallel else f"{key}: " if key.startswith("US-") else ""
                out.append(f"   {label}{', '.join(members)}")
        elif s["items"]:
            out.append(f"   {', '.join(s['items'])}")
        if s.get("remaining"):
            out.append(f"   {s['remaining']} more agent units")
    return "\n".join(out)


# --------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------


def profile_dirs(root: Path) -> tuple[list[str], list[str]]:
    """Code and test directories from the active profile (default: src, tests)."""
    state = root / ".sdd" / "profile"
    if state.exists():
        toml = root / "profiles" / state.read_text(encoding="utf-8").strip() / "profile.toml"
        if toml.exists():
            import tomllib

            cfg = tomllib.loads(toml.read_text(encoding="utf-8"))
            return cfg.get("trace_code", ["src"]), cfg.get("trace_tests", ["tests"])
    return ["src"], ["tests"]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", default=".", help="repository root (default: .)")
    ap.add_argument("--code", action="append", help="code directory (default: from profile, else src)")
    ap.add_argument("--tests", action="append", help="test directory (default: from profile, else tests)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check", help="validate the trace chain")
    c.add_argument("--strict", action="store_true", help="treat warnings as errors")
    m = sub.add_parser("matrix", help=f"write {MATRIX} and {STORY_INDEX}")
    m.add_argument("--check", action="store_true", help="fail if the file is out of date")
    n = sub.add_parser("next-id", help="print the next free ID for a prefix")
    n.add_argument("prefix", choices=PREFIXES)
    i = sub.add_parser("impact", help="list everything that depends on an item (for change requests)")
    i.add_argument("id")
    s = sub.add_parser("show", help="print one item with its links")
    s.add_argument("id")
    s.add_argument("--brief", action="store_true", help="two lines: links, files and the first 200 characters")
    li = sub.add_parser("list", help="one line per item: ID, status, title")
    li.add_argument("prefix", nargs="?", choices=PREFIXES)
    li.add_argument("--status", help="only items with this status")
    x = sub.add_parser("next", help=f"list the next workflow steps (phases from {WORKFLOW})")
    x.add_argument("--json", action="store_true", help="machine-readable output for orchestrators")
    limits = x.add_mutually_exclusive_group()
    limits.add_argument("--first", dest="limit", action="store_const", const=1, help="first agent unit and all gates")
    limits.add_argument("--limit", type=int, help="maximum agent units across phases, plus all human gates")
    sub.add_parser("summary", help="active status and trace counts as JSON")
    a = ap.parse_args(argv)
    if a.cmd == "next" and a.limit is not None and a.limit < 1:
        ap.error("--limit must be positive")

    root = Path(a.root).resolve()
    code_dirs, test_dirs = profile_dirs(root)
    model = load(root, a.code or code_dirs, a.tests or test_dirs)

    if a.cmd == "check":
        findings = check(model)
        for f in findings:
            print(f)
        errors = sum(f.level == "error" for f in findings)
        warnings = len(findings) - errors
        counts = {p: sum(k.startswith(p + "-") for k in model.items) for p in PREFIXES}
        print("items: " + ", ".join(f"{p}={n}" for p, n in counts.items()) + f"; markers={len(model.markers)}")
        print(f"{errors} error(s), {warnings} warning(s)")
        return 1 if errors or (a.strict and warnings) else 0
    if a.cmd == "matrix":
        stale = []
        for rel, text in generated(model, root).items():
            path = root / rel
            current = path.read_text(encoding="utf-8") if path.exists() else None
            if a.check:
                if current != text:
                    stale.append(rel)
            elif current != text:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
                print(f"wrote {rel}")
        if stale:
            print(f"out of date: {', '.join(stale)}; run `python tools/sdd_trace.py matrix`")
            return 1
        print("generated files are up to date" if a.check else "done")
        return 0
    if a.cmd == "next-id":
        print(next_id(model, a.prefix))
        return 0
    if a.cmd == "impact":
        print(impact(model, a.id))
        return 0 if a.id in model.items else 1
    if a.cmd == "summary":
        print(json.dumps(summary(model), separators=(",", ":")))
        return 0
    if a.cmd == "next":
        if model.findings:
            for finding in model.findings:
                print(finding, file=sys.stderr)
            return 1
        steps = next_steps(model, root)
        if a.limit is not None:
            steps = window(steps, a.limit)
        if a.json:
            print(json.dumps(steps, separators=(",", ":")))
        else:
            print(format_steps(steps))
        return 0
    if a.cmd == "list":
        print(listing(model, a.prefix, a.status) or "no items")
        return 0
    if a.cmd == "show":
        print(show(model, a.id, a.brief))
        return 0 if a.id in model.items else 1
    return 2


if __name__ == "__main__":
    sys.exit(main())
