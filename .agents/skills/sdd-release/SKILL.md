---
name: sdd-release
description: Use to prepare version bumps, notes and releases.
---

# Prepare a release

The steps below apply to project releases and leave `.sdd/template-version`
intact; it changes only when a template release is ported (`CONTRIBUTING.adoc`).

1. Run `python tools/sdd_check.py --done --code`: every implemented story and
   requirement must meet the definition of done. Do not release otherwise;
   report the gaps and the skill that fixes them.
2. See what would be released:
   ```bash
   python tools/sdd_release.py next     # SemVer from commits since the last tag
   python tools/sdd_release.py notes    # draft lines grouped by Added/Fixed/...
   ```
3. If *Unreleased* in `CHANGELOG.adoc` is empty or incomplete, add the
   relevant lines from `notes`, each with its requirement IDs, written for
   users rather than developers.
4. `python tools/sdd_release.py prepare` (or `prepare X.Y.Z` to override)
   moves *Unreleased* to the new version and updates the profile's version file.
5. Review open risks in `docs/architecture.adoc`; mention accepted ones in
   the changelog section.
6. Commit as `chore(release): vX.Y.Z`. Ask the person before
   `git tag vX.Y.Z && git push origin vX.Y.Z`; the tag triggers the Release
   workflow (checks, notes, PDF/HTML spec and SBOM attached).

## Finish

Check the prepared revision before tagging. Run `python tools/sdd_check.py`
and include `--code` if the version bump changed build or test inputs.
Report per AGENTS.md *Finish* and watch the Release workflow after tagging.

## Gotchas

- Before 1.0.0 a breaking change bumps the minor version; say so when proposing it.
- Commits that do not follow Conventional Commits count as patch changes.
