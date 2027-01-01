---
name: sdd-tests
description: Use for independent failing tests before implementation.
---

# Write tests first

Use an independent tester, including for regressions. Hand the orchestrator
the red evidence to commit with the approved baseline before implementation.

1. Read `python tools/sdd_context.py <ID> --skill tests` for the whole unit.
   Check story prerequisites on this branch. Use the existing public
   interface that exposes the outcome. Agree material contract changes
   through the design process before testing.
2. Get the profile (`python tools/sdd_profile.py current`) and read
   [references/markers.md](references/markers.md) for its marker syntax and
   test locations.
3. Per acceptance criterion and per FR at least one test, named after the
   behaviour, marked with every ID it verifies:
   ```python
   # @req US-001, FR-001
   def test_report_has_one_row_per_day(): ...
   ```
   NFRs: measurable tests where feasible, otherwise a manual `TC-xxx` in
   `docs/test-plan.adoc` ([assets/manual-test.adoc](assets/manual-test.adoc)).
   Derive expected results from the spec or a worked example. Never use
   production logic to compute them. Prefer real collaborators. Fake only
   external boundaries using verified contracts. Assert observable state
   or output so internal refactoring leaves the tests valid.
4. Run `python tools/sdd_check.py --code` once. Confirm existing tests
   pass and new tests fail for missing behaviour. For each criterion report the
   test name, ID, interface, expected and actual result. Fix setup errors
   before proceeding.
5. Delegated testers hand off here. Otherwise group eligible requirements
   for approval. Record only explicit approvals with `Status:: approved`
   and `Approved by:: <name>, <YYYY-MM-DD>`.

## Finish

Use the step 4 results per AGENTS.md *Finish*. Refresh spec checks after
approval edits. Preserve expected failures until approved implementation.
Use `sdd-implement` to check readiness.

## Gotchas

- Call code in-process; subprocess runs are not counted by coverage.
- A marker inside a string or docstring counts too; only put `@req` in comments.
