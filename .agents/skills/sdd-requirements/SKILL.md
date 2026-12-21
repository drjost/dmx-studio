---
name: sdd-requirements
description: Derive FR (EARS) and NFR (ISO 25010) from approved needs. Use when asked for requirements or when a change affects what the system shall do.
---

# Write requirements

1. Find needs without requirements: `python tools/sdd_trace.py check`
   (warnings). Read each with `python tools/sdd_trace.py show NEED-xxx`.
2. Write the smallest set of requirements that satisfies each need.
   - FR: one EARS sentence. Patterns: [references/ears.md](references/ears.md).
   - NFR: one ISO/IEC 25010 characteristic plus a number. Read
     [references/iso25010.md](references/iso25010.md) when choosing it.
3. Write items with free IDs (`python tools/sdd_trace.py next-id FR`); copy
   the format from [assets/items.adoc](assets/items.adoc).
4. Anything unclear becomes a question item in `docs/spec/questions.adoc`
   (`Status:: open`, `Traces to::` the item, `Asked::`) instead of a guess;
   copy the format from `../sdd-clarify/assets/question.adoc`.
5. Validation loop: run `python tools/sdd_validate.py spec`, fix every
   finding, repeat until clean.
6. A requirement becomes `approved` only when the person agrees, no question
   is open and a test exists; then add `Approved by:: <name>, <YYYY-MM-DD>` with the person's name.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-clarify` if questions are open, otherwise `sdd-stories`. Name NFRs still without a number.

## Gotchas

- "The system shall support X" is not testable: say what happens.
- Design is not a requirement ("using Redis") unless it is a real constraint;
  then trace it to the need that imposes it.
- Changing an approved requirement: set `Status:: obsolete`, add a new ID that
  traces to the same need, explain it in an ADR (`sdd-change` does this).
