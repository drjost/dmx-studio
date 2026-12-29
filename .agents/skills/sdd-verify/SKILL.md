---
name: sdd-verify
description: Use to check spec, traceability and completion before commit.
---

# Verify spec and traceability

Use the verified check for this state or run `python tools/sdd_check.py --code`
once. Fix findings within your role.
Report blockers and expected test failures during `sdd-tests`.
The command refreshes generated files, runs the spec validator, the trace
check and the profile's lint and test commands, then checks the definition
of done for every item marked `implemented` (step *done*). It prints details
only for failing steps (single steps: `sdd_validate.py`, `sdd_trace.py check`).

| Finding | Fix |
| --- | --- |
| no 'shall' / several 'shall' / no EARS pattern | edit drafts via `sdd-requirements`. Use `sdd-change` for approved text |
| ambiguous term, NFR without a number | replace with a measurable statement; ask if unknown |
| placeholder or open question on an approved item | resolve via `sdd-clarify` and route changes through `sdd-change` |
| must trace to stakeholder / need / requirement | add the `Traces to::` link; no parent means the item may be unnecessary: ask |
| has no test | restore coverage via `sdd-tests`. Preserve the approval history |
| missing or invalid 'Approved by' / decision-makers names nobody | ask the person; never fill in a name yourself |
| answered question without Answer / Applied in | complete the Q item in `docs/spec/questions.adoc` |
| code implements ... draft | check the ID against the behaviour. Correct a typo, or stop and request human approval for the draft. Keep accurate markers intact |
| obsolete marker target | compare behaviour and tests with the replacement using `sdd-change`. Never remove a marker just to clear a finding |
| unknown or duplicate ID | fix the typo; never reuse IDs, use `next-id` |
| missing anchor | add `[#ID]` on the line above the heading |
| asciidoctor message | fix the AsciiDoc at the reported line |
| DOD-2 / DOD-3 / DOD-4 | verify behaviour, tests and trace links first. Complete status and changelog only for work that passes |
| DOR-6 / DOD-7 missing links | run `sdd-risk` and `sdd-architecture` for the listed extended items and review the evidence |
| DOD-6 related ADR proposed | ask the person to accept or reject it |
| skill findings | follow the message; see agentskills.io/specification |

Items that are `approved` with code but not yet `implemented` are listed by
`sdd_trace.py next` under *verify*. Batch the IDs with
`python tools/sdd_check.py --done <IDs>`. Confirm behaviour and passing tests before
marking an item `implemented`. A story appears under *verify* once all its requirements
are implemented and the story is still open. Check each acceptance criterion,
then recheck the story after completing the status and changelog updates.

Warnings may stay, but report them. Summarise for the person in a few lines:
counts, errors fixed, warnings left. Commit generated files with the change.

## Finish

Repeat affected checks after edits only. Report per AGENTS.md *Finish*.
Use `sdd-review` when checks pass, otherwise route the first failure.
