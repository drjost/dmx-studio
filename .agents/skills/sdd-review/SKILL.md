---
name: sdd-review
description: Review a change against the spec and the definition of done; report findings by severity. Use for a review, a pull request or before a merge.
---

# Review against the spec

1. Get the change: `git diff --stat <base>...HEAD`, then the diff of the
   files that matter. List the IDs it touches (`@req` markers, spec diffs).
2. Run `python tools/sdd_check.py --ci --code` and `python tools/sdd_check.py
   --done <ID>` for each story or requirement in the change. Failures are
   blocking findings; check DOD-7 (design as built) yourself.
3. Check, per touched ID (`sdd_trace.py show <ID>`):
   - Does the code do what the requirement says, nothing more? Flag
     behaviour without a requirement and oversized solutions.
   - Does each acceptance criterion have a test that would fail without the change?
   - Are error cases and NFR limits tested?
   - Did the design change without an update to `docs/architecture.adoc` or an ADR?
   - Changed approved requirements: obsolete-and-replace, with an ADR?
   - Security: input validation, secrets, permissions on new entry points.
4. Report findings as blocking / should fix / nit, each with file:line and
   the requirement ID. Start with a two-sentence summary: what changed, is
   it ready.
5. The pull request description should state: decision, rationale, risks,
   and how it was verified. Flag it if missing.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
for blocking findings, the skill that fixes them (`sdd-implement`, `sdd-tests`, `sdd-requirements`); if none, the person decides on the merge.

## Gotchas

- Green CI only proves code matches the spec; also ask whether the spec
  still matches the stakeholder need.
