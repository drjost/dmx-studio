---
name: sdd-change
description: Handle a change request - impact analysis, obsolete and replace items, plan. Use when existing behaviour or a requirement must change.
---

# Handle a change request

1. Find what is affected: search the spec for the topic, then run
   `python tools/sdd_trace.py impact <ID>` for each hit. It lists every
   dependent item with its status, plus the test and code files.
2. Write the impact as a short list for the person: items to change, items
   to obsolete, new items, tests and code files touched, risk.
3. After agreement, update the spec:
   - `draft` items: edit in place
   - `approved` or `implemented` items: set `Status:: obsolete`, add a new ID
     tracing to the same need, and an ADR explaining the change (`sdd-decision`)
   - a new need: `sdd-stakeholders`
4. Continue with `sdd-tests` and `sdd-implement`; remove `@req` markers that
   point to obsolete items or move them to the new IDs.
5. Definition of done for every new or changed ID that is implemented:
   `python tools/sdd_check.py --done <ID> --code`; the obsolete IDs drop out.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-tests` and `sdd-implement` for the new IDs; list the tests and code `impact` found.

## Gotchas

- Renumbering or deleting items breaks history and links; always obsolete.
