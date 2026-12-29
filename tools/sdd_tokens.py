#!/usr/bin/env python3
"""Check common agent inputs against static budgets (TADR-0013)."""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdd_validate as validate  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


def estimate(text: str) -> int:
    """Conservative proxy for the template's English prose. Not a provider measurement."""
    return (len(text.encode("utf-8")) * 2 + 6) // 7


def inputs(root: Path):
    skills = root / ".agents/skills"
    yield "AGENTS.md", (root / "AGENTS.md").read_text(encoding="utf-8"), 450
    for name, files, budget in [
        ("skills", skills.glob("*/SKILL.md"), 450),
        ("roles", (root / ".agents/roles").glob("*.md"), 250),
    ]:
        descriptions = []
        for f in sorted(files):
            header = validate._frontmatter(f.read_text(encoding="utf-8"))
            if not header:
                raise ValueError(f"{f}: missing frontmatter")
            meta = header[0]
            descriptions.append(f"{meta['name']}: {meta['description']}")
        if not descriptions:
            raise ValueError(f"no {name} found")
        yield name, "\n".join(descriptions), budget
    for rel, budget in [("sdd-orchestrate/SKILL.md", 550), ("sdd-orchestrate/assets/handoff.md", 120),
                        ("sdd-orchestrate/references/models.md", 500), ("sdd-review/SKILL.md", 800)]:
        yield rel, (skills / rel).read_text(encoding="utf-8"), budget


def check(root: Path, count=estimate) -> int:
    failed = False
    for name, text, limit in inputs(root):
        size = count(text)
        failed |= size > limit
        print(f"{'FAIL' if size > limit else 'PASS'} {name} {size}/{limit}")
    return int(failed)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["check"])
    parser.add_argument("--encoding", help="optional installed tiktoken encoding, e.g. o200k_base")
    args = parser.parse_args(argv)
    count = estimate
    if args.encoding:
        try:
            import tiktoken
            encoder = tiktoken.get_encoding(args.encoding)
        except (ImportError, ValueError, OSError) as exc:
            parser.error(str(exc))

        def count(text):
            return len(encoder.encode_ordinary(text))
    print("Token budgets:", args.encoding or "estimate (UTF-8 bytes / 3.5)")
    try:
        return check(ROOT, count)
    except (ValueError, KeyError, OSError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    sys.exit(main())
