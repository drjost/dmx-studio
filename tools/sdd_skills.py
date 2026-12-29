#!/usr/bin/env python3
"""Make the canonical skills (.agents/skills) and sub-agent roles
(.agents/roles) visible to agents that read other folders.

    python tools/sdd_skills.py sync     # skills: link (or copy); roles: write adapters
    python tools/sdd_skills.py check    # fail if a copy or an adapter is out of date
    python tools/sdd_skills.py models   # tier per skill, model per tier and tool

Skills: a symlink is used where the file system allows it; otherwise they are
copied (for example on Windows without developer mode).
Roles: each .agents/roles/<name>.md is copied to the sub-agent folder of each
tool, with that tool's file name (same frontmatter: name, description). If
.sdd/workflow.toml has model names for the tool, the copy also gets a `model`
line for the role's fallback tier; the source stays free of model names.
Standard library only.
"""

from __future__ import annotations

import filecmp
import json
import os
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdd_trace as tr  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / ".agents" / "skills"
TARGETS = [ROOT / ".claude" / "skills"]
ROLES = ROOT / ".agents" / "roles"
# (tool, folder, file suffix) per tool that supports project sub-agents / custom agents.
# The tool name selects the table [models.<tool>] in .sdd/workflow.toml.
ROLE_TARGETS = [
    ("claude", ROOT / ".claude" / "agents", ".md"),
    ("copilot", ROOT / ".github" / "agents", ".agent.md"),
]


def with_model(text: str, model: str) -> str:
    """Add a `model` line at the end of the frontmatter."""
    if not model:
        return text
    value = model if re.fullmatch(r"[\w.-]+", model) else json.dumps(model, ensure_ascii=False)
    head, sep, body = text.partition("\n---\n")
    return f"{head}\nmodel: {value}{sep}{body}"


def role_adapters() -> dict[Path, str]:
    out = {}
    cfg = tr.load_config(ROOT)
    for src in sorted(ROLES.glob("*.md")):
        text = src.read_text(encoding="utf-8")
        if f"\nname: {src.stem}\n" not in text.split("\n---", 1)[0] + "\n":
            raise SystemExit(f"{src.relative_to(ROOT)}: frontmatter name must be '{src.stem}'")
        tier = tr.model_tier(cfg, src.stem.removeprefix("sdd-"), role=True)
        for tool, folder, suffix in ROLE_TARGETS:
            model = cfg.get("models", {}).get(tool, {}).get(tier, "")
            out[folder / (src.stem + suffix)] = with_model(text, model)
    return out


def stale_roles() -> list[Path]:
    want = role_adapters()
    bad = [p for p, t in want.items() if not p.exists() or p.read_text(encoding="utf-8") != t]
    for _, folder, suffix in ROLE_TARGETS:
        if folder.is_dir():
            bad += [p for p in folder.glob(f"sdd-*{suffix}") if p not in want]
    return bad


def _same(a: Path, b: Path) -> bool:
    cmp = filecmp.dircmp(a, b)
    if cmp.left_only or cmp.right_only or cmp.diff_files or cmp.funny_files:
        return False
    return all(_same(a / d, b / d) for d in cmp.common_dirs)


def sync() -> int:
    for target in TARGETS:
        target.parent.mkdir(parents=True, exist_ok=True)
        if target.is_symlink() and target.resolve() == SOURCE.resolve():
            print(f"ok     {target.relative_to(ROOT)} -> {SOURCE.relative_to(ROOT)}")
            continue
        if target.is_symlink() or target.is_file():
            target.unlink()
        elif target.exists():
            shutil.rmtree(target)
        try:
            os.symlink(os.path.relpath(SOURCE, target.parent), target, target_is_directory=True)
            print(f"link   {target.relative_to(ROOT)}")
        except OSError:
            shutil.copytree(SOURCE, target)
            print(f"copy   {target.relative_to(ROOT)} (symlinks not available)")
    want = role_adapters()
    for path in stale_roles():
        if path in want:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(want[path], encoding="utf-8")
            print(f"write  {path.relative_to(ROOT)}")
        else:
            path.unlink()
            print(f"remove {path.relative_to(ROOT)}")
    return 0


def check() -> int:
    bad = [t for t in TARGETS if not (t.exists() and (t.is_symlink() or _same(SOURCE, t)))]
    for t in bad:
        print(f"out of date: {t.relative_to(ROOT)}; run `python tools/sdd_skills.py sync`")
    roles = stale_roles()
    for p in roles:
        print(f"out of date: {p.relative_to(ROOT)}; run `python tools/sdd_skills.py sync`")
    return 1 if bad or roles else 0


def models() -> int:
    cfg = tr.load_config(ROOT)
    by_tier: dict[str, list[str]] = {}
    print(f"profile: {tr.model_profile(cfg)} (by-task: use sdd_quality.py select)")
    for skill, tier in cfg.get("skills", {}).items():
        if tier != tr.BY_TASK:
            tier = tr.model_tier(cfg, skill)
        by_tier.setdefault(tier, []).append(skill)
    for tier in (*tr.TIERS, tr.BY_TASK):
        print(f"{tier}: {', '.join(by_tier.get(tier, [])) or '-'}")
    tools = cfg.get("models", {})
    for tool, names in tools.items():
        print(f"models for {tool}: " + ", ".join(f"{t} = {names.get(t, '-')}" for t in tr.TIERS))
    print("other tools: verify the session meets the required tier" if tools else "no model names set")
    return 0


if __name__ == "__main__":
    commands = {"sync": sync, "check": check, "models": models}
    cmd = commands.get(sys.argv[1] if len(sys.argv) > 1 else "")
    sys.exit(cmd() if cmd else (print(__doc__) or 2))
