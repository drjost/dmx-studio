#!/usr/bin/env python3
"""Select a model, protect the test hand-off and measure requirement outcomes."""
import argparse
import json
import math
import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from datetime import UTC, datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdd_trace as tr  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
IMPLEMENT = ("sdd-implement", "sdd-bugfix")


def escalate(tier, failures):
    if failures < 0:
        raise ValueError("negative failure count")
    level = tr.TIERS.index(tier) + failures // 2
    if level >= len(tr.TIERS):
        raise ValueError("strong exhausted: stop and ask a person")
    return tr.TIERS[level]


def select(root, args):
    baseline = git(root, "rev-parse", "HEAD")
    if args.baseline:
        baseline = git(root, "rev-parse", "--verify", "--end-of-options", args.baseline + "^{commit}")
        git(root, "merge-base", "--is-ancestor", baseline, "HEAD")
        bad = protected(root, baseline)
        if bad:
            raise ValueError(f"protected changes before retry: {bad}")
    cfg = tr.load_config(root)
    if args.skill not in cfg["skills"]:
        raise ValueError("unknown skill")
    risk = args.risk
    if args.skill in IMPLEMENT and not args.id:
        raise ValueError("implementation requires --id US/FR/NFR")
    if args.id:
        model = tr.load(root, *tr.profile_dirs(root))
        if args.id not in model.items:
            raise ValueError(f"unknown ID {args.id}")
        _, reqs = tr.scope(model, args.id)
        if any(r.process == "extended" for r in reqs):
            risk = "critical"
        if args.skill in IMPLEMENT:
            if (args.failures or args.blocking) and not args.baseline:
                raise ValueError("use --baseline with the original tester commit for retries")
            if not args.baseline and git(root, "status", "--porcelain"):
                raise ValueError("commit the approved tester baseline before selecting implementation")
            failed = [c.id for c in tr.readiness(model, args.id) if c.ok is False]
            if failed or not args.red:
                raise ValueError(f"confirm readiness and --red (DOR-5), gaps: {failed}")
            automated = {i for m in model.markers if m.is_test for i in m.ids}
            if risk == "isolated" and (len(reqs) != 1 or reqs[0].id not in automated):
                risk = "normal"
    if args.blocking:
        risk = "critical"
    tier = escalate(tr.model_tier(cfg, args.skill, risk=risk), args.failures)
    name = cfg.get("models", {}).get(args.tool, {}).get(tier)
    if not name or (args.available is not None and name not in args.available):
        raise ValueError(f"{tier} model unavailable for {args.tool}: {name}. Verify access or configure a replacement")
    print(json.dumps(dict(profile=tr.model_profile(cfg), skill=args.skill, risk=risk, tier=tier,
                          model=name, tool=args.tool, failures=args.failures, baseline=baseline)))


def git(root, *args):
    return subprocess.run(["git", *args], cwd=root, check=True, stdout=subprocess.PIPE,
                          encoding="utf-8", errors="surrogateescape").stdout.rstrip("\n")


def baseline_dirs(root, base):
    """Use the tester's committed settings even when the working tree has changed."""
    if not git(root, "ls-tree", base, "--", ".sdd/profile"):
        return ["src"], ["tests"]
    profile = git(root, "show", f"{base}:.sdd/profile").strip()
    cfg = tomllib.loads(git(root, "show", f"{base}:profiles/{profile}/profile.toml"))
    return cfg.get("trace_code", ["src"]), cfg.get("trace_tests", ["tests"])


def protected(root, base, head=None, *, code_only=False):
    base = git(root, "rev-parse", "--verify", "--end-of-options", base + "^{commit}")
    code, tests = baseline_dirs(root, base)
    target = [head] if head else []
    changes = git(root, "diff", "--no-renames", "--name-status", "-z", base, *target, "--").split("\0")[:-1]
    paths = dict(zip(changes[1::2], changes[::2], strict=True))
    if not head:
        # A staged edit can be hidden by restoring just the working copy.
        staged = git(root, "diff", "--cached", "--no-renames", "--name-status", "-z", base, "--").split("\0")[:-1]
        for path, status in zip(staged[1::2], staged[::2], strict=True):
            paths.setdefault(path, status)
        for path in git(root, "ls-files", "-zo", "--exclude-standard").split("\0")[:-1]:
            paths.setdefault(path, "A")

    def production(path):
        return (any(path.startswith(d + "/") for d in code)
                and not any(path.startswith(d + "/") for d in tests)
                and not path.lower().endswith((".csproj", ".props", ".targets", ".toml", ".yml", ".yaml",
                                               ".config", ".ini", ".editorconfig", ".gitattributes", ".gitignore")))

    if tr.MATRIX in paths:
        # CI checks the final generated files separately. Local hand-offs require an exact match.
        matrix = root / tr.MATRIX
        staged_ok = (head or tr.MATRIX not in staged[1::2] or
                     not git(root, "diff", "--name-only", "--", tr.MATRIX))
        if head or (staged_ok and matrix.is_file() and not matrix.is_symlink() and
                    matrix.read_text(encoding="utf-8") == tr.matrix(tr.load(root, code, tests))):
            del paths[tr.MATRIX]
    if code_only and not any(map(production, paths)):
        return []
    existing = set(git(root, "ls-tree", "-rz", "--name-only", base, "--", *tests).split("\0"))
    return sorted(p for p, status in paths.items() if not production(p) and not (
        status == "A" and p not in existing and any(p.startswith(d + "/unit/") for d in tests)
        and Path(p).suffix in {".py", ".cs", ".cpp", ".cc", ".c", ".rs", ".ts", ".js", ".java"}
        and Path(p).name not in {"conftest.py", "__init__.py"}))


def guard(root, args):
    if args.commits:
        base = git(root, "merge-base", "--", args.base, "HEAD")
        commits = git(root, "rev-list", "--no-merges", f"{base}..HEAD").splitlines()
        for rev in commits:
            parent = rev + "^"
            if not git(root, "ls-tree", parent, "--", ".sdd/profile"):
                continue  # initial profile installation or upstream template maintenance
            bad = protected(root, parent, rev, code_only=True)
            if bad:
                raise ValueError(f"{rev}: separate implementation from protected changes: {bad}")
    else:
        bad = protected(root, args.base)
        if bad:
            raise ValueError(f"protected changes since tester hand-off: {bad}")
    print("implementation scope OK")


def read_usage(path):
    """Import numeric per-skill usage only. Never copy provider logs or prompts."""
    entries = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(entries, list) or not entries:
        raise ValueError("usage must be a non-empty JSON list")
    fields = {"input", "output", "cached", "tool", "rework", "peak", "window"}
    for e in entries:
        if not isinstance(e, dict) or set(e) - fields - {"skill"} or not {"input", "output"} <= e.keys():
            raise ValueError("usage requires input, output and skill, see docs/quality.adoc")
        if not isinstance(e.get("skill"), str) or not re.fullmatch("sdd-[a-z0-9-]+", e["skill"]):
            raise ValueError("invalid skill name")
        if any(type(e[k]) is not int or e[k] < 0 for k in fields.intersection(e)):
            raise ValueError("token counters must be nonnegative integers")
        if e.get("cached", 0) > e["input"] or e.get("rework", 0) > e["input"] + e["output"]:
            raise ValueError("cached or rework count exceeds total")
        if ("peak" in e or "window" in e) and (
            not e.get("window") or "peak" not in e or e["peak"] > e["window"]
        ):
            raise ValueError("context peak requires a matching positive window")
    return entries


def usage_summary(rows):
    entries = [e for row in rows for e in row.get("usage", [])]
    by_skill = defaultdict(int)
    for e in entries:
        by_skill[e["skill"]] += e["input"] + e["output"]
    result = {"runs": sum(bool(r.get("usage")) for r in rows), "by_skill": dict(by_skill)}
    for key in ("input", "output", "cached", "tool", "rework"):
        result[key] = sum(e[key] for e in entries) if all(key in e for e in entries) else None
    result["max_context_fraction"] = max((e["peak"] / e["window"] for e in entries if "peak" in e), default=None)
    return result


def summary(rows):
    n = len(rows)
    accepted = sum(r["outcome"] == "accepted" for r in rows)
    first = sum(r["outcome"] == "accepted" and len(r["attempts"]) == 1 for r in rows)
    escalated = sum(len({a.split("=", 1)[0] for a in r["attempts"]}) > 1 for r in rows)
    result = dict(runs=n, accepted=accepted, first_pass_rate=first / n if n else None,
                  escalation_rate=escalated / n if n else None,
                  rework=sum(len(r["attempts"]) - 1 for r in rows),
                  regressions=sum(r["regressions"] for r in rows))
    for i, severity in enumerate(("blocking", "should_fix", "nit")):
        result[severity] = sum(r["findings"][i] for r in rows)
    for field in ("tokens", "usd"):
        values = [r[field] for r in rows if r[field] is not None]
        result[field + "_missing"] = n - len(values)
        result[field] = sum(values) if len(values) == n else None
    result["usd_per_accepted"] = result["usd"] / accepted if accepted and result["usd"] is not None else None
    result["tokens_per_accepted"] = result["tokens"] / accepted if accepted and result["tokens"] is not None else None
    if any(r.get("usage") for r in rows):
        result["usage"] = usage_summary(rows)
    estimates = [r["estimated_tokens"] for r in rows if r.get("estimated_tokens") is not None]
    if estimates:
        result.update(estimated_tokens=sum(estimates), estimated_runs=len(estimates))
    return result


def metrics(root, args):
    directory = root / ".sdd/metrics"
    if args.command == "report":
        rows = [json.loads(p.read_text(encoding="utf-8")) for p in sorted(directory.glob("*.json"))]
        groups = defaultdict(list)
        for row in rows:
            groups[row["profile"] + "/" + row["attempts"][0]].append(row)
        print(json.dumps({"total": summary(rows), "by_start": {k: summary(v) for k, v in groups.items()}},
                         indent=2, sort_keys=True))
        return
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", args.run):
        raise ValueError("use a unique run name with letters, digits, _ or -")
    path = directory / (args.run + ".json")
    if args.command == "regression":
        row = json.loads(path.read_text(encoding="utf-8"))
        if row["outcome"] != "accepted":
            raise ValueError("regressions require an accepted run")
        row["regressions"] += 1
        path.write_text(json.dumps(row) + "\n", encoding="utf-8")
        return
    if not re.fullmatch(r"N?FR-[0-9]+", args.id):
        raise ValueError("record one FR or NFR per run")
    levels = []
    for attempt in args.attempt:
        tier, _, model = attempt.partition("=")
        if tier not in tr.TIERS or not model.strip():
            raise ValueError("each --attempt needs tier=model")
        levels.append(tr.TIERS.index(tier))
    if levels != sorted(levels):
        raise ValueError("attempts cannot downgrade")
    if any(x is not None and (x < 0 or not math.isfinite(x)) for x in [*args.findings, args.tokens, args.usd]):
        raise ValueError("counts and costs must be finite and nonnegative")
    usage = read_usage(args.usage_file) if args.usage_file else []
    if usage:
        args.tokens = sum(e["input"] + e["output"] for e in usage)
    if args.estimated_tokens is not None and args.estimated_tokens < 0:
        raise ValueError("estimated tokens must be nonnegative")
    row = dict(usage=usage, estimated_tokens=args.estimated_tokens,
               id=args.id, profile=tr.model_profile(tr.load_config(root)), attempts=args.attempt,
               outcome=args.outcome, findings=args.findings, tokens=args.tokens, usd=args.usd,
               regressions=0, recorded=datetime.now(UTC).isoformat(), revision=git(root, "rev-parse", "HEAD"))
    directory.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8") as f:
        print(json.dumps(row), file=f)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    route = commands.add_parser("select", help="resolve the minimum tier for a task")
    route.add_argument("skill")
    route.add_argument("tool")
    route.add_argument("--id")
    route.add_argument("--baseline", help="original approved test commit for rework")
    route.add_argument("--red", action="store_true", help="tester confirmed the intended failure")
    route.add_argument("--risk", choices=["isolated", "normal", "critical"], default="normal")
    route.add_argument("--blocking", action="store_true")
    route.add_argument("--failures", type=int, default=0, help="consecutive failures since initial selection")
    route.add_argument("--available", action="append", help="repeat for each available model name")
    check = commands.add_parser("guard", help="check the implementation diff against a test baseline")
    check.add_argument("base")
    check.add_argument("--commits", action="store_true", help="audit individual PR commits")
    record = commands.add_parser("record", help="record one complete requirement run locally")
    record.add_argument("run")
    record.add_argument("id")
    record.add_argument("outcome", choices=["accepted", "blocked"])
    record.add_argument("--attempt", action="append", required=True)
    costs = record.add_mutually_exclusive_group()
    costs.add_argument("--tokens", type=int, help="provider-reported total")
    costs.add_argument("--estimated-tokens", type=int, help="estimate, excluded from measured totals")
    costs.add_argument("--usage-file", type=Path, help="per-skill JSON counters, see docs/quality.adoc")
    record.add_argument("--usd", type=float)
    record.add_argument("--findings", type=int, nargs=3, default=[0, 0, 0], metavar=("BLOCKING", "SHOULD", "NIT"))
    commands.add_parser("regression").add_argument("run")
    commands.add_parser("report", help="aggregate the local records as JSON")
    args = parser.parse_args(argv)
    try:
        {"select": select, "guard": guard}.get(args.command, metrics)(ROOT, args)
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
