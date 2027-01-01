---
name: sdd-review
description: Use for independent spec and code review before merge.
---

# Review against the spec

Use a fresh Strong reviewer independent of implementation. Review the spec,
tests, diff and checks before reading the author’s rationale. Prefer another
model family if available at Strong. Confirm the guarded code commit range
against the tester baseline. Record the reviewer, model and exact revision.
Block on missing independent evidence or unresolved blocking findings.

1. Get the change: `git diff --stat <base>...HEAD`, then the diff of the
   files that matter. List the IDs it touches (`@req` markers, spec diffs).
2. Run `python tools/sdd_check.py --ci --code` once for the revision.
   Omit `--code` if a verified profile run covers identical inputs.
   Use `python tools/sdd_check.py --done <IDs>` for the completed items
   together. Failures block review. Check DOD-7 yourself.
3. Use `python tools/sdd_context.py <ID> --skill review` per unit.
   **Spec**
   - Does the selected process match the impact or the person's override?
     Review extended risk and design evidence, and check that all affected
     gates have explicit approvals.
   - Does the code do what the requirement says, nothing more? Flag
     behaviour without a requirement and oversized solutions.
   - Does each acceptance criterion have a test that would fail without the change?
   - Are error cases and NFR limits tested?
   - Did the design change without an update to `docs/architecture.adoc` or an ADR?
   - Compare approved text and IDs with the base. Flag deleted or
     renumbered items, edits in place and unexplained status downgrades.
   - For replacements, compare `sdd_trace.py impact` for both IDs with
     the original list. Check the ADR, named approval, shared requirements
     and every removed marker. Look for obsolete behaviour left in code
     and active stories or tests still relying on a retired ID.
   **Engineering**
   - Check module boundaries, simplicity, independent expected results,
     contract fidelity of fakes and test stability under refactoring.
   - Security: input validation, secrets, permissions on new entry points.
4. Group findings by pass as blocking / should fix / nit, each with file:line and
   the requirement ID. Summarise the change and readiness.
5. The pull request description should state: decision, rationale, risks,
   and how it was verified. Flag it if missing.

## Finish

Report step 2 per AGENTS.md *Finish*. Leave stale generated files visible
for the author. Route blockers to the relevant skill. A person decides on
the merge.

## Gotchas

- Checks see declared links. Review unmarked behaviour and confirm that
  the resulting specification still meets the stakeholder need.
