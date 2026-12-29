#!/usr/bin/env python3
"""One command for all spec checks, run by every sdd-* skill when it finishes.

    python tools/sdd_check.py           # regenerate generated files, validate, trace check
    python tools/sdd_check.py --code    # also run the profile's lint and test commands
    python tools/sdd_check.py --ci      # do not write: fail if generated files are stale
    python tools/sdd_check.py --ready US-003   # definition of ready for a story or requirement
    python tools/sdd_check.py --done US-003 --code   # definition of done, with lint and tests
    python tools/sdd_check.py --done --code     # all implemented items, grouped successes
    python tools/sdd_check.py --done --verbose  # full details per item

The default run also checks the automatic definition-of-done criteria of
every story and requirement marked `implemented` (step "done").
With --done --code the profile runs once for all IDs in this invocation.

Prints one line per step and the full output only for steps that fail, to keep
agent context small, then a short "next" block: the next workflow steps
(from `sdd_trace.py next`), the gates waiting for a person, and hints.
Skills end by passing that block on to the person.
Standard library only, Python 3.11+.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAX_LINES = 30  # failing output shown per step; keeps agent context small
sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdd_trace as tr  # noqa: E402

FIX = {
    "matrix": "run `python tools/sdd_trace.py matrix` and commit the generated files",
    "validate": "fix the spec findings (skill sdd-verify has a table of fixes)",
    "trace": "fix the trace chain (skill sdd-verify)",
    "lint": "fix the lint findings (`python tools/sdd_profile.py run format` may help)",
    "test": "check why tests fail (DOR-5). Report expected failures before implementation. Never weaken a test",
    "done": "bring the listed items up to the definition of done (`sdd_check.py --done ID`)",
}


def done_candidates(model: tr.Model) -> list[str]:
    """Stories and requirements whose status claims they are done."""
    return sorted((i.id for i in model.items.values() if i.prefix in tr.REQ_PREFIXES + ("US",)
                   and i.status == "implemented"), key=tr._sort_key)


def done_sweep() -> tuple[bool, list[str]]:
    """Automatic DoD criteria (without generated files and test runs) for all implemented items."""
    code_dirs, test_dirs = tr.profile_dirs(ROOT)
    model = tr.load(ROOT, code_dirs, test_dirs)
    ids = done_candidates(model)
    gaps = []
    for i in ids:
        bad = [c for c in tr.doneness(model, ROOT, i, generated_files=False) if c.ok is False]
        if bad:
            gaps.append(f"{i}: " + "; ".join(f"{c.id} {c.text}" for c in bad))
    return not gaps, gaps if gaps else [f"{len(ids)} implemented item(s) meet the automatic criteria"]


def next_block(failed: list[str], limit: int = 3) -> list[str]:
    """What to do next: failures first, then agent steps, gates and hints."""
    out = [f"fix   {name}: {FIX[name]}" for name in failed]
    code_dirs, test_dirs = tr.profile_dirs(ROOT)
    model = tr.load(ROOT, code_dirs, test_dirs)
    try:
        steps = tr.next_steps(model, ROOT)
    except ValueError as exc:
        return out + [f"fix   workflow: {exc}"]
    agent = [s for s in steps if s["actor"] != "human"]
    gates = [s for s in steps if s["actor"] == "human"]
    for s in agent[:limit]:
        items = f" for {', '.join(s['items'][:6])}" + (" ..." if len(s["items"]) > 6 else "") if s["items"] else ""
        out.append(f"next  {s['skill'] or s['id']}{items}: {s['action']}")
    for s in gates:
        out.append(f"gate  {s['id']} (a person decides){': ' + ', '.join(s['items']) if s['items'] else ''}")
    if not steps and not failed:
        out.append("next  nothing open in the spec: sdd-review before a merge, sdd-release when asked, "
                   "or sdd-stakeholders for a new feature")
    if any(s["id"] == "implement" for s in agent):
        out.append("hint  run sdd-risk / sdd-architecture first if a story adds components, data or interfaces")
    if len(agent) > limit:
        out.append(f"hint  {len(agent) - limit} more step(s): python tools/sdd_trace.py next")
    return out


def steps(ci: bool, code: bool, strict: bool) -> list[tuple[str, list[str]]]:
    py = [sys.executable]
    flag = ["--strict"] if strict else []
    out = [
        ("matrix", py + ["tools/sdd_trace.py", "matrix"] + (["--check"] if ci else [])),
        ("validate", py + ["tools/sdd_validate.py"] + flag),
        ("trace", py + ["tools/sdd_trace.py", "check"] + flag),
    ]
    if code:
        out.extend(profile_steps())
    return out


def profile_steps() -> list[tuple[str, list[str]]]:
    if not (ROOT / ".sdd" / "profile").exists():
        print("skip   lint/test: no language profile applied (python tools/sdd_profile.py apply NAME)")
        return []
    return [(s, [sys.executable, "tools/sdd_profile.py", "run", s]) for s in ("lint", "test")]


def run_step(name: str, cmd: list[str]) -> bool:
    r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    lines = (r.stdout + r.stderr).strip().splitlines()
    if r.returncode:
        print(f"FAIL   {name}: {' '.join(cmd[1:])}")
        if len(lines) > MAX_LINES:
            print(f"  ... {len(lines) - MAX_LINES} earlier line(s) cut; full output: python {' '.join(cmd[1:])}")
            lines = lines[-MAX_LINES:]
        print("\n".join("  " + x for x in lines))
    else:
        print(f"ok     {name}" + (f": {lines[-1]}" if lines else ""))
    return r.returncode == 0


def gate_report(kind: str, ids: list[str], code: bool, verbose: bool = False) -> int:
    """Definition of ready or done (docs/constitution.adoc) for story or requirement IDs."""
    import sdd_validate as v

    code_dirs, test_dirs = tr.profile_dirs(ROOT)
    model = tr.load(ROOT, code_dirs, test_dirs)
    if kind == "done" and not ids:
        ids = done_candidates(model)
        if not ids:
            print("no story or requirement is 'implemented' yet")
            return 0
    stale = tr.stale_files(model, ROOT) if kind == "done" else None
    profile_results: list[tr.Criterion] | None = None
    rep = v.Report()
    v.check_spec(ROOT, rep)
    compact = kind == "done" and not verbose and len(ids) > 1
    reminders: dict[str, int] = {}
    failed = 0
    for ident in ids:
        if ident not in model.items:
            print(f"{ident}: not found")
            failed += 1
            continue
        try:
            crit = tr.readiness(model, ident) if kind == "ready" else tr.doneness(model, ROOT, ident, stale=stale)
        except ValueError as e:
            print(e)
            failed += 1
            continue
        stories, reqs = tr.scope(model, ident)
        scope = {i.id for i in stories + reqs}
        spec_errors = [f"{x.where}: {x.message}" for x in rep.items
                       if x.level == "error" and any(f" {i}" in f" {x.where}" for i in scope)]
        if spec_errors:
            crit.insert(0, tr.Criterion("SPEC", False, "spec validation errors: " + "; ".join(spec_errors)))
        if kind == "done" and code:
            if profile_results is None:
                profile_results = [tr.Criterion("DOD-1", run_step(name, cmd), f"{name} passes")
                                   for name, cmd in profile_steps()]
            crit[1:1] = profile_results
        bad = list(dict.fromkeys(c.id for c in crit if c.ok is False))
        if compact:
            for c in crit:
                if c.ok is None:
                    key = f"{c.id} {c.text}"
                    reminders[key] = reminders.get(key, 0) + 1
                elif not c.ok:
                    print(f"{ident} {c.id} {c.text}")
            if bad:
                print(f"{ident} not met: {', '.join(bad)}")
        else:
            title = "Definition of ready" if kind == "ready" else "Definition of done"
            print(f"{title} for {ident} (scope: {', '.join(sorted(scope, key=tr._sort_key))})")
            print("\n".join("  " + str(c) for c in crit))
            manual = [c.id for c in crit if c.ok is None]
            verdict = "not met: " + ", ".join(bad) if bad else "met (automatic criteria)"
            print(f"  => {verdict}; confirm manually: {', '.join(manual)}")
        failed += bool(bad)
    if compact:
        print(f"DONE {len(ids) - failed}/{len(ids)} automatic criteria met, {failed} failed")
        for reminder, count in reminders.items():
            print(f"Manual ({count}): {reminder}")
        if not profile_results:
            print("Lint/tests not run")
    return 1 if failed else 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--verbose", action="store_true", help="show all criteria per ID with --done")
    ap.add_argument("--ci", action="store_true", help="check generated files instead of writing them")
    ap.add_argument("--code", action="store_true", help="also run the profile's lint and test commands")
    ap.add_argument("--strict", action="store_true", help="treat warnings as errors")
    ap.add_argument("--no-next", action="store_true", help="skip the next-steps block")
    ap.add_argument("--ready", nargs="+", metavar="ID", help="check the definition of ready (US/FR/NFR)")
    ap.add_argument("--done", nargs="*", metavar="ID",
                    help="check the definition of done (US/FR/NFR); no ID: every implemented item")
    a = ap.parse_args(argv)
    if a.ready:
        return gate_report("ready", a.ready, a.code)
    if a.done is not None:
        return gate_report("done", a.done, a.code, a.verbose)
    failed = []
    for name, cmd in steps(a.ci, a.code, a.strict):
        if not run_step(name, cmd):
            failed.append(name)
    ok, lines = done_sweep()
    if ok:
        print(f"ok     done: {lines[0]}")
    else:
        failed.append("done")
        print("FAIL   done: definition of done (docs/constitution.adoc) for implemented items")
        print("\n".join("  " + x for x in lines[:MAX_LINES]))
        if len(lines) > MAX_LINES:
            print(f"  ... {len(lines) - MAX_LINES} more; python tools/sdd_check.py --done")
    print("all checks passed" if not failed else f"{len(failed)} step(s) failed: {', '.join(failed)}")
    if not a.no_next:
        print("\n".join(["", "Next (tell the person):"] + ["  " + x for x in next_block(failed)]))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
