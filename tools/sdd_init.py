#!/usr/bin/env python3
"""Initialise a fresh copy. Only a verified upstream bundle can be removed."""
import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sdd_profile as profiles  # noqa: E402
import sdd_release as release  # noqa: E402
import sdd_trace as tr  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = Path(".sdd/template")
MANIFEST = BUNDLE / "manifest.json"
OWNERS = ".github/CODEOWNERS"
UPSTREAM = "https://github.com/drjost/sdd-template"


def empty_errors(root):
    model = tr.load(root, *tr.profile_dirs(root))
    issues = [str(f) for f in model.findings]
    if model.items:
        issues.append("inherited items: " + ", ".join(sorted(model.items)))
    if model.markers:
        issues.append(f"{len(model.markers)} inherited @req marker(s)")
    if tr.next_id(model, "ADR") != "ADR-0001":
        issues.append("first project decision must be ADR-0001")
    if not model.items:
        for step in tr.next_steps(model, root):
            if step["actor"] == "human":
                issues.append("inherited gate " + step["id"])
    return issues


def snapshot(root):
    """Fingerprint only known upstream assets. Normalise checkout line endings."""
    files = [root / "README.adoc", root / OWNERS]
    for path in (root / BUNDLE).rglob("*"):
        if path.is_symlink():
            raise ValueError(f"unexpected symlink: {path}")
        if path.is_file() and path != root / MANIFEST:
            if path.suffix != ".adoc" and path != root / BUNDLE / "migrate.py":
                raise ValueError(f"unexpected file: {path}")
            files.append(path)
    return {p.relative_to(root).as_posix(): hashlib.sha256(p.read_text(encoding="utf-8").encode()).hexdigest()
            for p in sorted(files)}


def verify(root):
    if not (root / MANIFEST).is_file():
        raise ValueError("no upstream manifest; already initialised or an older project")
    owners = (root / OWNERS).read_text(encoding="utf-8").splitlines()
    if any(line.strip() and not line.lstrip().startswith("#") for line in owners):
        raise ValueError("the upstream template must not assign project owners")
    if (root / "CHANGELOG.adoc").read_text(encoding="utf-8").strip() != "= Changelog\n\n== [Unreleased]":
        raise ValueError("expected an empty project changelog")
    expected = json.loads((root / MANIFEST).read_text(encoding="utf-8"))
    actual = snapshot(root)
    if actual != expected:
        changed = sorted(k for k in actual.keys() | expected.keys() if actual.get(k) != expected.get(k))
        raise ValueError("preserve local edits before initialisation: " + ", ".join(changed))
    return actual


def readme(name, purpose, version):
    return f"""= {name}

{purpose}

== Development

See link:docs/constitution.adoc[project rules], link:docs/process.adoc[workflow]
and link:docs/index.adoc[specification]. Run these commands from the repository root.

[source,bash]
----
python tools/sdd_profile.py run setup
python tools/sdd_check.py --code
python tools/sdd_trace.py next --first
----

== Template provenance

{UPSTREAM}/releases/tag/template-v{version}[SDD Template {version}]
provides the original process, tools and template history.
Keep the template attribution and review licensing for project contributions.
"""


def owners_text(owners):
    if not owners:
        return "# Set project owners with write access, e.g. * @org/team\n"
    if not all(re.fullmatch(r"@[A-Za-z0-9][A-Za-z0-9-]*(?:/[A-Za-z0-9_.-]+)?", o) for o in owners):
        raise ValueError("each owner must be @user or @org/team")
    return "* " + " ".join(dict.fromkeys(owners)) + "\n"


def initialise(root, profile, name, purpose, owners):
    if root != profiles.ROOT:
        raise ValueError("run the initializer from the target checkout")
    if profile not in {p.parent.name for p in (root / "profiles").glob("*/profile.toml")}:
        raise ValueError("unknown profile")
    if any(not v.strip() or len(v.splitlines()) != 1 or v != v.strip() for v in (name, purpose)):
        raise ValueError("name and purpose must be nonempty single lines without surrounding whitespace")
    if (root / ".sdd/profile").exists():
        raise ValueError("profile already applied; preserve the project and follow the migration guide")
    version = release.template_version(root)
    paths = [root / rel for rel in (".sdd", BUNDLE, MANIFEST, "README.adoc", ".github", OWNERS,
                                    ".github/dependabot.yml", "docs", "docs/constitution.adoc")]
    skel = root / "profiles" / profile / "skeleton"
    paths.extend([root / ".sdd/profile", root / "profiles", skel.parent, skel])
    for src in skel.rglob("*"):
        paths.extend((src, root / src.relative_to(skel)))
    if any(p.is_symlink() for p in paths):
        raise ValueError("refusing to initialise through symlinks")
    assets = verify(root)
    problems = empty_errors(root)
    if problems:
        raise ValueError("; ".join(problems))
    constitution = root / "docs/constitution.adoc"
    text = constitution.read_text(encoding="utf-8")
    for field, value in (("Name", name), ("Purpose", purpose), ("Language profile", profile)):
        text, count = re.subn(rf"^{field}:: <[^\n>]+>$", lambda _, line=f"{field}:: {value}": line, text, flags=re.M)
        if count != 1:
            raise ValueError(f"expected a single unfilled {field} in the constitution")
    owners_file = owners_text(owners)
    profiles.apply(profile)
    constitution.write_text(text, encoding="utf-8")
    (root / OWNERS).write_text(owners_file, encoding="utf-8")
    (root / "README.adoc").write_text(readme(name, purpose, version), encoding="utf-8")
    for rel in assets:
        if Path(rel).is_relative_to(BUNDLE):
            (root / rel).unlink()
    (root / MANIFEST).unlink()
    for folder in sorted((root / BUNDLE).rglob("*"), reverse=True):
        if folder.is_dir():
            folder.rmdir()
    (root / BUNDLE).rmdir()
    print("Project ready. Review licensing, owners and quality targets. Next: python tools/sdd_profile.py run setup")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", nargs="?")
    parser.add_argument("--name")
    parser.add_argument("--purpose")
    parser.add_argument("--owner", action="append", default=[])
    parser.add_argument("--snapshot", action="store_true", help="upstream only: refresh the cleanup manifest")
    args = parser.parse_args(argv)
    try:
        if args.snapshot:
            if profiles.current() or not (ROOT / BUNDLE / "maintenance.adoc").is_file():
                raise ValueError("only snapshot the upstream template")
            (ROOT / MANIFEST).write_text(json.dumps(snapshot(ROOT), indent=2) + "\n", encoding="utf-8")
        elif args.profile and args.name and args.purpose:
            initialise(ROOT, args.profile, args.name, args.purpose, args.owner)
        else:
            parser.error("provide PROFILE --name NAME --purpose PURPOSE [--owner OWNER]")
    except (ValueError, OSError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
