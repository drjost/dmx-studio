#!/usr/bin/env python3
"""Read linked source sections for one story or requirement without truncating criteria."""
import argparse
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdd_trace as tr  # noqa: E402


def source(root: Path, item: tr.Item) -> str:
    """Use parsed line boundaries, but retain verbatim blocks in the original text."""
    raw = (root / item.path).read_text(encoding="utf-8")
    if item.prefix == "ADR":
        return raw.rstrip()
    lines = tr._strip(raw).splitlines()
    start = item.line - 1
    depth = len(tr.HEADING_RE.match(lines[start])[1])
    end = len(lines)
    for i in range(start + 1, len(lines)):
        heading = tr.ANY_HEADING_RE.match(lines[i])
        if heading and (len(heading[1]) <= depth or tr.HEADING_RE.match(lines[i])):
            end = i
            if tr.ANCHOR_LINE_RE.match(lines[i - 1]):
                end -= 1
            break
    return "\n".join(raw.splitlines()[start:end]).rstrip()


def architecture(root: Path, ids: set[str]) -> list[str]:
    path = root / "docs/architecture.adoc"
    if not path.exists():
        return []
    raw = path.read_text(encoding="utf-8")
    lines = raw.splitlines()
    masked = tr._strip(raw).splitlines()
    starts = [i for i, line in enumerate(masked) if line.startswith("== ")]
    sections = []
    for start, end in zip(starts, starts[1:] + [len(lines)], strict=True):
        text = re.sub(r"`[^`]*`", "", "\n".join(masked[start:end]))
        if ids.intersection(tr.REF_RE.findall(text)):
            sections.append("\n".join(lines[start:end]).rstrip())
    return sections


def glossary(root: Path, context: str) -> list[str]:
    """Select single-line term/meaning rows from the template's arc42 table."""
    path = root / "docs/architecture.adoc"
    if not path.exists():
        return []
    active = False
    rows = []
    for line in tr._strip(path.read_text(encoding="utf-8")).splitlines():
        if line.startswith("== "):
            active = line.strip().casefold() == "== glossary"
        elif active and line.startswith("|") and line.count("|") >= 2:
            _, term, meaning = line.split("|", 2)
            term = term.strip()
            if not term or (term == "Term" and meaning.strip() == "Meaning"):
                continue
            if re.search(rf"(?<!\w){re.escape(term)}(?!\w)", context, re.I):
                rows.append(line)
    return rows


def build(root: Path, model: tr.Model, ident: str, skill: str) -> str:
    if ident not in model.items:
        raise ValueError(f"{ident}: not found")
    if model.findings:
        raise ValueError("ambiguous specification: run sdd_trace.py check")
    stories, reqs = tr.scope(model, ident)
    # Include co-requirements of linked stories without walking the entire project.
    ids = {i.id for i in stories + reqs}
    ids.update(ref for s in stories for ref in s.traces if ref.startswith(("FR-", "NFR-")))
    direct = ids.copy()
    for key in direct & model.items.keys():
        item = model.items[key]
        links = re.findall(r"(?<!\\)<<((?:N?FR|ADR)-\d+)(?:,[^>]*)?>>", re.sub(r"`[^`]*`", "", item.body))
        ids.update(ref for ref in item.traces + links if ref.startswith(("FR-", "NFR-", "ADR-")))
    ids.update(ref for i in model.items.values() if i.id in ids and i.prefix in tr.REQ_PREFIXES for ref in i.needs)
    core = ids.copy()
    ids.update(i.id for i in model.items.values() if i.prefix in ("Q", "TC", "ADR")
               and i.status not in ("obsolete", "superseded", "rejected", "deprecated")
               and core.intersection(i.traces))
    missing = ids - model.items.keys()
    if missing:
        raise ValueError("missing links: " + ", ".join(sorted(missing)))
    sections = architecture(root, ids)
    for section in sections:
        ids.update(ref for ref in tr.REF_RE.findall(tr._strip(section))
                   if ref.startswith("ADR-") and ref in model.items)
    parts = []
    for key in sorted(ids, key=tr._sort_key):
        item = model.items[key]
        parts.append(f"{item.path}:{item.line}\n{source(root, item)}")
    if sections:
        parts.append("docs/architecture.adoc\n" + "\n".join(sections))
    if not any(s.startswith("== Glossary\n") for s in sections):
        rows = glossary(root, "\n".join(parts))
        if rows:
            parts.append("docs/architecture.adoc - Glossary\n" + "\n".join(rows))
    for story in stories:
        for ref in story.blockers:
            parts.append(f"{story.id} blocked by {ref}: {model.items[ref].status or 'unset'}")
    for label, is_test in (("Tests", True), ("Code", False)):
        if not is_test and skill == "tests":
            continue
        paths = {str(m.path) for m in model.markers if m.is_test == is_test and ids.intersection(m.ids)}
        parts.append(f"{label}: {', '.join(sorted(paths)) or '-'}")
    return "\n\n".join(parts)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("id")
    parser.add_argument("--skill", required=True, choices=["implement", "tests", "review", "bugfix"])
    parser.add_argument("--root", type=Path, default=Path.cwd())
    args = parser.parse_args(argv)
    try:
        model = tr.load(args.root, *tr.profile_dirs(args.root))
        print(build(args.root, model, args.id, args.skill))
    except ValueError as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
