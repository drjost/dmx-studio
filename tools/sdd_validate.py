#!/usr/bin/env python3
"""Spec validator for spec-driven development.

Checks the *quality* of the specification, where sdd_trace.py checks its
*links*:

  spec     requirement quality after ISO/IEC/IEEE 29148 (singular, verifiable,
           unambiguous), EARS sentence patterns, measurable NFRs, user story
           form and acceptance criteria, open questions blocking approval,
           a person named in 'Approved by' / ADR decision-makers,
           AsciiDoc anchors, and every cross reference pointing to an anchor
  template baseline version and empty starting state (explicit check or upstream only)
  skills   agent skills against the Agent Skills specification (agentskills.io),
           token budgets, a model tier for every skill and role
  render   AsciiDoc build of docs/index.adoc with warnings as errors
           (needs `asciidoctor`; skipped with a notice if it is missing)

Usage:
    python tools/sdd_validate.py                 # all checks
    python tools/sdd_validate.py spec skills     # selected checks
    python tools/sdd_validate.py --strict        # warnings fail too
    python tools/sdd_validate.py --require-render  # fail if asciidoctor is missing

Standard library only, Python 3.11+.
"""

from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdd_trace as tr  # noqa: E402

# Words that make a requirement ambiguous or unverifiable (ISO/IEC/IEEE 29148
# lists similar "unbounded or ambiguous terms").
VAGUE = [
    "appropriate", "adequate", "as appropriate", "as far as possible", "as much as possible",
    "as soon as possible", "at least as", "best", "easy", "easily", "efficient", "efficiently",
    "fast", "flexible", "intuitive", "if possible", "minimal", "maximal", "normally",
    "optimal", "quick", "quickly", "reasonable", "robust", "seamless", "simple", "state of the art",
    "sufficient", "typically", "user-friendly", "user friendly", "usually", "various", "etc",
    "and/or", "almost", "approximately", "some", "several", "many", "few", "support",
]
PLACEHOLDER = re.compile(r"\b(TBD|TBC|TODO|FIXME)\b|\?\?\?|<[^<>]*>")
EARS = re.compile(r"^(the\b|when\b|while\b|if\b|where\b)", re.I)
SHALL = re.compile(r"\bshall\b", re.I)
WEAK = re.compile(r"\b(should|may|might|could|can|will|must)\b", re.I)
GWT = tr.GWT_RE
STORY = re.compile(r"\bas an?\b.*\bi want\b.*\bso that\b", re.I | re.S)
GATED = ("NEED", "FR", "NFR")
OPEN_Q = re.compile(r"^\s*[*-]\s*(Q-\d+)\b[^(]*\(([^)]*)\)")
ANCHOR = re.compile(r"^\[(?:#|\[)([A-Z]+-\d+)")
ANY_ANCHOR = re.compile(r"\[#([\w-]+)[\].,]|\[\[([\w-]+)[\],]")
XREF = re.compile(r"<<([\w-]+)(?:,[^>]*)?>>|xref:[^\[#]*#([\w-]+)\[")
PRIORITIES = {"must", "should", "could", "won't", "wont"}
# Characteristics that are often verified by presence or absence, not by a number.
QUALITATIVE = {"security", "safety", "compatibility", "functional suitability"}

SKILL_DIRS = (".agents/skills",)
NAME_RE = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
PORTABLE_KEYS = {"name", "description", "license", "compatibility", "metadata", "allowed-tools"}
LINK_RE = re.compile(r"\]\(([^)#\s]+)\)")


class Report:
    def __init__(self) -> None:
        self.items: list[tr.Finding] = []

    def error(self, where: str, msg: str) -> None:
        self.items.append(tr.Finding("error", where, msg))

    def warn(self, where: str, msg: str) -> None:
        self.items.append(tr.Finding("warning", where, msg))


# --------------------------------------------------------------------------
# Spec quality
# --------------------------------------------------------------------------


def _text(it: tr.Item) -> str:
    return " ".join(it.body.split())


def check_spec(root: Path, rep: Report) -> None:
    code_dirs, test_dirs = tr.profile_dirs(root)
    model = tr.load(root, code_dirs, test_dirs)
    open_q = tr.open_questions(model)
    for path in sorted({root / it.path for it in model.items.values()} | set(root.glob("docs/spec/*.adoc"))):
        lines = tr._strip(path.read_text(encoding="utf-8")).splitlines()
        for no, line in enumerate(lines, 1):
            if OPEN_Q.match(line):
                rep.warn(f"{path.relative_to(root)}:{no}",
                         "question as a list item: move it to docs/spec/questions.adoc as a [#Q-NNN] item")
            h = tr.HEADING_RE.match(line)
            if h and path.suffix == ".adoc" and h.group(1).startswith("="):
                prev = next((x for x in reversed(lines[: no - 1]) if x.strip()), "")
                a = ANCHOR.match(prev)
                if not a or a.group(1) != h.group(2):
                    rep.warn(f"{path.relative_to(root)}:{no} {h.group(2)}",
                             f"add the anchor [#{h.group(2)}] above the heading so <<{h.group(2)}>> links work")

    for it in model.items.values():
        where = f"{it.path}:{it.line} {it.id}"
        text = _text(it)
        status = it.status
        if status == "obsolete":
            continue
        if not it.title:
            rep.error(where, "missing title after the ID")
        if "process" in it.fields and (it.prefix not in tr.REQ_PREFIXES or it.process not in tr.PROCESSES):
            rep.error(where, "Process must be minimal, standard or extended on an FR/NFR")
        if it.prefix in tr.REQ_PREFIXES:
            if not text:
                rep.error(where, "no requirement sentence")
                continue
            n = len(SHALL.findall(text))
            if n == 0:
                rep.error(where, "no 'shall': state the requirement as '... the system shall ...'")
            elif n > 1:
                rep.warn(where, f"{n}× 'shall': split into singular requirements")
            if not EARS.match(text):
                rep.warn(where, "does not start with an EARS pattern (The/When/While/If/Where)")
            elif text.lower().startswith("if ") and not re.search(r",\s*then\b", text, re.I):
                rep.warn(where, "unwanted-behaviour pattern needs 'If <condition>, then the system shall ...'")
            weak = sorted({w.lower() for w in WEAK.findall(text)})
            if weak:
                rep.warn(where, f"weak modal verb(s) {', '.join(weak)}: use 'shall' only")
            low = f" {text.lower()} "
            vague = [v for v in VAGUE if re.search(rf"(?<![\w-]){re.escape(v)}(?![\w-])", low)]
            if vague:
                rep.warn(where, f"ambiguous term(s): {', '.join(vague)}; replace with a measurable statement")
            quality = it.fields.get("quality", "").strip().lower()
            if it.prefix == "NFR" and quality not in QUALITATIVE and not re.search(r"\d", text):
                rep.warn(where, "NFR without a number: add a measurable criterion")
            if it.prefix == "FR" and it.fields.get("priority", "").strip().lower() not in PRIORITIES:
                rep.warn(where, "Priority should be must, should, could or won't")
        if it.prefix == "US":
            if not STORY.search(text):
                rep.warn(where, "story should read 'As a <role>, I want <goal>, so that <benefit>'")
            if not GWT.search(it.body):
                (rep.error if status in {"approved", "implemented"} else rep.warn)(
                    where, "no Given/When/Then acceptance criterion")
        if it.prefix == "NEED" and it.fields.get("priority", "").strip().lower() not in PRIORITIES:
            rep.warn(where, "Priority should be must, should, could or won't")
        if status in {"approved", "implemented"}:
            if PLACEHOLDER.search(it.body) or PLACEHOLDER.search(it.title):
                rep.error(where, f"is '{status}' but still contains a placeholder (TBD, TODO, <...>)")
            if it.id in open_q:
                rep.error(where, f"is '{status}' but has open question(s) {', '.join(open_q[it.id])}")
            if it.prefix in GATED and not it.approved:
                rep.error(where, f"is '{status}' but needs a valid 'Approved by:: <name>, <YYYY-MM-DD>'")
        if it.prefix == "ADR" and status == "accepted":
            who = it.fields.get("decision-makers", "")
            if not who.strip() or "<" in who:
                rep.error(where, "is 'accepted' but :decision-makers: names nobody")
        if it.prefix == "Q" and status == "open" and not it.fields.get("asked", "").strip():
            rep.warn(where, "add 'Asked:: <YYYY-MM-DD>, <who asked>'")


def check_xrefs(root: Path, rep: Report) -> None:
    """Every <<target>> in docs/ must point to an anchor defined somewhere in docs/."""
    docs = root / "docs"
    files = sorted(f for f in docs.rglob("*.adoc") if "template" not in f.name) if docs.is_dir() else []
    anchors: set[str] = set()
    texts = {f: tr._strip(f.read_text(encoding="utf-8")) for f in files}
    for text in texts.values():
        for m in ANY_ANCHOR.finditer(text):
            anchors.add(m.group(1) or m.group(2))
    for f, text in texts.items():
        for no, line in enumerate(text.splitlines(), 1):
            line = re.sub(r"`[^`]*`", "", line)  # literal text in backticks is not a reference
            for m in XREF.finditer(line):
                target = m.group(1) or m.group(2)
                if target not in anchors:
                    rep.error(f"{f.relative_to(root)}:{no}", f"cross reference <<{target}>> has no matching anchor")


# --------------------------------------------------------------------------
# Skills (Agent Skills specification)
# --------------------------------------------------------------------------


def _frontmatter(text: str) -> tuple[dict[str, str], int] | None:
    m = re.match(r"^---\n(.*?)\n---\n", text, re.S)
    if not m:
        return None
    data: dict[str, str] = {}
    key = None
    for line in m.group(1).splitlines():
        km = re.match(r"^([A-Za-z][\w-]*):\s*(.*)$", line)
        if km:
            key = km.group(1)
            data[key] = km.group(2).strip().strip("\"'")
        elif key and line.startswith((" ", "\t")):
            data[key] = (data[key] + " " + line.strip()).strip()
    return data, m.group(0).count("\n")


# Token budgets (docs/process.adoc, TADR-0008); about 4 characters per token.
BUDGET_AGENTS_MD = 2400
BUDGET_DESCRIPTION = 200
BUDGET_SKILL_MD = 4000
ROLE_DIR = ".agents/roles"


def check_budgets(root: Path, rep: Report) -> None:
    agents = root / "AGENTS.md"
    if agents.exists() and len(agents.read_text(encoding="utf-8")) > BUDGET_AGENTS_MD:
        n = len(agents.read_text(encoding="utf-8"))
        rep.warn("AGENTS.md", f"{n} characters (budget {BUDGET_AGENTS_MD}): every session loads it; "
                              "move details to docs/process.adoc")
    roles = root / ROLE_DIR
    for role in sorted(roles.glob("*.md")) if roles.is_dir() else []:
        fm = _frontmatter(role.read_text(encoding="utf-8"))
        desc = fm[0].get("description", "") if fm else ""
        if not desc:
            rep.error(str(role.relative_to(root)), "missing description in frontmatter")
        elif len(desc) > BUDGET_DESCRIPTION:
            rep.error(str(role.relative_to(root)),
                      f"description has {len(desc)} characters (budget {BUDGET_DESCRIPTION})")


def check_models(root: Path, rep: Report) -> None:
    """Model tiers in the workflow file (ADR-0081): every skill and role has a known tier."""
    cfg = tr.load_config(root)
    if not cfg:
        return
    try:
        tr.model_profile(cfg)
    except ValueError as exc:
        rep.error(tr.WORKFLOW, str(exc))
    skills = {p.parent.name for d in SKILL_DIRS for p in (root / d).glob("*/SKILL.md")}
    roles = {p.stem.removeprefix("sdd-") for p in (root / ROLE_DIR).glob("*.md")}
    for table, names, allowed in (("skills", skills, (*tr.TIERS, tr.BY_TASK)), ("roles", roles, tr.TIERS)):
        where = f"{tr.WORKFLOW} [{table}]"
        tiers = cfg.get(table, {})
        for name in sorted(names - set(tiers)):
            rep.error(where, f"no model tier for '{name}' (one of: {', '.join(allowed)})")
        for name, tier in tiers.items():
            if name not in names:
                rep.error(where, f"'{name}' does not exist in .agents/{table}/")
            elif tier not in allowed:
                rep.error(where, f"unknown tier '{tier}' for '{name}' (one of: {', '.join(allowed)})")
    for tool, models in cfg.get("models", {}).items():
        where = f"{tr.WORKFLOW} [models.{tool}]"
        missing = [t for t in tr.TIERS if not isinstance(models.get(t), str) or not models[t].strip()]
        if missing:
            rep.error(where, f"no model name for {', '.join(missing)}; name all tiers or remove the table")
        extra = sorted(set(models) - set(tr.TIERS))
        if extra:
            rep.error(where, f"unknown tier(s): {', '.join(extra)} (one of: {', '.join(tr.TIERS)})")


def check_skills(root: Path, rep: Report) -> None:
    check_budgets(root, rep)
    check_models(root, rep)
    found = False
    for base in SKILL_DIRS:
        d = root / base
        if not d.is_dir():
            continue
        for skill in sorted(p for p in d.iterdir() if p.is_dir()):
            found = True
            where = str(skill.relative_to(root))
            md = skill / "SKILL.md"
            if not md.exists():
                rep.error(where, "missing SKILL.md")
                continue
            text = md.read_text(encoding="utf-8")
            fm = _frontmatter(text)
            if fm is None:
                rep.error(where, "SKILL.md must start with YAML frontmatter (--- ... ---)")
                continue
            data, _ = fm
            name, desc = data.get("name", ""), data.get("description", "")
            if not NAME_RE.fullmatch(name) or len(name) > 64:
                rep.error(where, f"name '{name}' must be 1-64 lowercase letters, digits and single hyphens")
            if name != skill.name:
                rep.error(where, f"name '{name}' must match the directory name '{skill.name}'")
            if any(w in name for w in ("claude", "anthropic")):
                rep.error(where, "name must not contain 'claude' or 'anthropic' (rejected by some agents)")
            if not 1 <= len(desc) <= 1024:
                rep.error(where, f"description must be 1-1024 characters (has {len(desc)})")
            elif len(desc) > BUDGET_DESCRIPTION:
                rep.error(where, f"description has {len(desc)} characters (budget {BUDGET_DESCRIPTION}): "
                                 "every session loads it")
            elif not re.search(r"\b(use|when)\b", desc, re.I):
                rep.warn(where, "description should say when to use the skill")
            if len(data.get("compatibility", "")) > 500:
                rep.error(where, "compatibility must be at most 500 characters")
            extra = sorted(set(data) - PORTABLE_KEYS)
            if extra:
                rep.warn(where, f"non-portable frontmatter key(s): {', '.join(extra)}")
            if len(text) > BUDGET_SKILL_MD:
                rep.error(where, f"SKILL.md has {len(text)} characters (budget {BUDGET_SKILL_MD}); "
                                 "move details to references/")
            n = text.count("\n")
            if n > 500:
                rep.error(where, f"SKILL.md has {n} lines; keep it under 500 and move details to references/")
            elif n > 200:
                rep.warn(where, f"SKILL.md has {n} lines; consider moving details to references/")
            for link in LINK_RE.findall(text):
                if "://" in link:
                    continue
                if not (skill / link).exists() and not (root / link).exists():
                    rep.error(where, f"link target '{link}' does not exist")
    if not found:
        rep.warn(".agents/skills", "no skills found")


# --------------------------------------------------------------------------
# AsciiDoc rendering
# --------------------------------------------------------------------------


def check_render(root: Path, rep: Report, required: bool) -> None:
    index = root / "docs" / "index.adoc"
    if not index.exists():
        return
    exe = shutil.which("asciidoctor")
    if not exe:
        (rep.error if required else rep.warn)("docs/index.adoc", "asciidoctor not installed; render check skipped")
        return
    proc = subprocess.run(
        [exe, "--failure-level", "WARN", "-o", "-", str(index)],
        cwd=root, capture_output=True, text=True,
    )
    for line in proc.stderr.splitlines():
        if line.strip():
            rep.error("docs/index.adoc", line.replace("asciidoctor: ", "").strip())
    if proc.returncode and not proc.stderr.strip():
        rep.error("docs/index.adoc", f"asciidoctor failed with exit code {proc.returncode}")


# --------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("checks", nargs="*", help="spec, skills, template, render (default: all)")
    ap.add_argument("--root", default=".")
    ap.add_argument("--strict", action="store_true", help="treat warnings as errors")
    ap.add_argument("--require-render", action="store_true", help="fail if asciidoctor is missing")
    a = ap.parse_args(argv)
    root = Path(a.root).resolve()
    checks = a.checks or ["spec", "skills", "template", "render"]
    unknown = set(checks) - {"spec", "skills", "template", "render"}
    if unknown:
        ap.error(f"unknown check(s): {', '.join(sorted(unknown))}")
    rep = Report()
    if "spec" in checks:
        check_spec(root, rep)
        check_xrefs(root, rep)
    if "template" in checks:
        import sdd_release as release

        try:
            release.template_version(root)
            upstream = (root / ".sdd/template").is_dir() and not (root / ".sdd/profile").exists()
            if a.checks or upstream:
                import sdd_init as init

                for problem in init.empty_errors(root):
                    rep.error("template", problem)
                if (root / init.BUNDLE).is_dir():
                    init.verify(root)
        except (OSError, ValueError) as exc:
            rep.error(str(release.TEMPLATE_VERSION), str(exc))
    if "skills" in checks:
        check_skills(root, rep)
    if "render" in checks:
        check_render(root, rep, a.require_render)
    for f in rep.items:
        print(f)
    errors = sum(f.level == "error" for f in rep.items)
    warnings = len(rep.items) - errors
    print(f"checks: {', '.join(checks)}; {errors} error(s), {warnings} warning(s)")
    return 1 if errors or (a.strict and warnings) else 0


if __name__ == "__main__":
    sys.exit(main())
