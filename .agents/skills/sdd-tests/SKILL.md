---
name: sdd-tests
description: Write failing tests with @req markers before the code and keep the test plan current. Use after stories exist and before implementing.
---

# Write tests first

1. Read the story: `python tools/sdd_trace.py show US-xxx` (lists linked FR/NFR).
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
4. Run `python tools/sdd_profile.py run test`: the new tests must fail for
   missing behaviour. A test that passes before the code exists tests nothing.
5. With the person's agreement set the requirement to `Status:: approved`
   and add `Approved by:: <name>, <YYYY-MM-DD>` with the person's name.

## Finish

Run `python tools/sdd_check.py --code` and report as in AGENTS.md *Finish*. Usual next step:
gate: the person approves the requirements whose tests now fail for the right reason; then `sdd-implement`.

## Gotchas

- Call code in-process; subprocess runs are not counted by coverage.
- A marker inside a string or docstring counts too; only put `@req` in comments.
