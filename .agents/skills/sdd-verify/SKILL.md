---
name: sdd-verify
description: Run all checks, fix spec, trace and definition-of-done findings, regenerate files. Use before a commit or pull request or when a check fails.
---

# Verify spec and traceability

Run `python tools/sdd_check.py --code`, fix, repeat until all pass. It
regenerates the generated files, then runs the spec validator, the trace
check and the profile's lint and test commands, then checks the definition
of done for every item marked `implemented` (step *done*). It prints details
only for failing steps (single steps: `sdd_validate.py`, `sdd_trace.py check`).

| Finding | Fix |
| --- | --- |
| no 'shall' / several 'shall' / no EARS pattern | rewrite as one EARS sentence or split (`sdd-requirements`) |
| ambiguous term, NFR without a number | replace with a measurable statement; ask if unknown |
| placeholder or open question on an approved item | resolve it (`sdd-clarify`) or set the item back to `draft` |
| must trace to stakeholder / need / requirement | add the `Traces to::` link; no parent means the item may be unnecessary: ask |
| has no test | write one (`sdd-tests`) or set the status back to `draft` |
| has no 'Approved by' / decision-makers names nobody | ask the person; never fill in a name yourself |
| answered question without Answer / Applied in | complete the Q item in `docs/spec/questions.adoc` |
| code implements ... draft | get the requirement approved first, or remove the marker |
| unknown or duplicate ID | fix the typo; never reuse IDs, use `next-id` |
| missing anchor | add `[#ID]` on the line above the heading |
| asciidoctor message | fix the AsciiDoc at the reported line |
| DOD-2 / DOD-3 / DOD-4 | add the `@req` marker, set `Status:: implemented`, add the changelog line with the ID |
| DOD-6 related ADR proposed | ask the person to accept or reject it |
| skill findings | follow the message; see agentskills.io/specification |

Items that are `approved` with code but not yet `implemented` are listed by
`sdd_trace.py next` under *verify*: run `python tools/sdd_check.py --done <ID>`
for each, fix what it reports, then set `Status:: implemented`.

Warnings may stay, but report them. Summarise for the person in a few lines:
counts, errors fixed, warnings left. Commit generated files with the change.

## Finish

Run `python tools/sdd_check.py --code` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-review` if everything passes; otherwise the skill that fixes the first failure.
