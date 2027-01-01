---
name: sdd-implement
description: Use to implement approved requirements after red tests.
---

# Implement

Check `python tools/sdd_check.py --ready <ID>` for the whole story or
standalone requirement. Reuse an identical verified readiness check.
If a criterion fails, stop and tell the person which one and which skill
fixes it. Confirm the manual ones yourself: the tests fail for the missing
behaviour (use the tests-phase evidence or rerun if unavailable). Verify
risk and design assessments for extended work and any relevant changes.

Use the assigned model and committed tester baseline.
Preserve tests, spec, tooling and configuration. Commit production changes
separately after `python tools/sdd_quality.py guard <baseline>` passes.
Only the orchestrator completes steps 6–8.

Steps:
1. Read `python tools/sdd_context.py <ID> --skill implement` and check any unlinked constraints.
2. Work through the committed red tests one observable behaviour at a time.
   Keep the entire approved baseline intact. Route gaps back to the tester.
   Write the smallest code that makes the failing tests pass. Follow the
   architecture; if it does not fit, stop and use `sdd-architecture` first.
3. Mark implementing functions or classes once: `@req FR-012` in a comment.
4. Iterate with focused tests. Format before running
   `python tools/sdd_check.py --code` once on the final code. Fix failures
   and repeat after changes.
5. If delegated as implementer, hand off here with the IDs, checks and
   proposed changelog entry. The orchestrator completes steps 6–8.
6. Set completed requirements to `Status:: implemented`. Update the story
   once all its requirements and acceptance criteria are satisfied (DOD-3).
7. Add a line under *Unreleased* in `CHANGELOG.adoc` that names the story or
   requirement IDs.
8. Refresh generated files and spec checks with `python tools/sdd_check.py`.
   Confirm all completed IDs with `python tools/sdd_check.py --done <IDs>`
   and report the manual review (DOD-7). Use `sdd-verify` for findings.

## Finish

Report the checks above per AGENTS.md *Finish*. Continue with `sdd-review`
and a pull request. A person approves the merge.

## Gotchas

- No code beyond the tests and requirements: no speculative options, no
  unrequested refactoring. Extra behaviour needs its own requirement.
- New dependencies need the person's approval and an ADR.
- If a test seems wrong, do not change it to pass: check the requirement,
  and ask.
