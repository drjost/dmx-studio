---
name: sdd-requirements
description: Use to derive EARS and quality requirements from approved needs.
---

# Write requirements

1. Find needs without requirements: `python tools/sdd_trace.py check`
   (warnings). Read each with `python tools/sdd_trace.py show NEED-xxx`.
   Check terms against the glossary in `docs/architecture.adoc`. Use one
   name per concept within a domain. Probe ambiguous roles and state
   transitions with a concrete counterexample. Route gaps to `sdd-clarify`.
2. Write the smallest set of requirements that satisfies each need.
   - FR: one EARS sentence. Patterns: [references/ears.md](references/ears.md).
   - NFR: one ISO/IEC 25010 characteristic plus a number. Read
     [references/iso25010.md](references/iso25010.md) when choosing it.
3. Write items with free IDs (`python tools/sdd_trace.py next-id FR`); copy
   the format from [assets/items.adoc](assets/items.adoc).
4. Use the process chosen by `sdd-orchestrate` or the person. On drafts,
   record `Process:: minimal` or `Process:: extended` below the status.
   Omit the field for standard. Review the selection if scope changes.
5. Send product ambiguities to `sdd-clarify`, design trade-offs to
   `sdd-decision`. Apply established conventions for routine details.
6. After validation, tests and clarification, group eligible IDs for
   explicit approval. Record `Approved by:: <name>, <YYYY-MM-DD>` only
   for IDs the person approved. Delegates hand off to the orchestrator.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-clarify` for open questions. Follow `next` for stories, reviews or tests.

## Gotchas

- "The system shall support X" is not testable: say what happens.
- Design is not a requirement ("using Redis") unless it is a real constraint;
  then trace it to the need that imposes it.
- Use `sdd-change` before editing approved behaviour. Keep the current
  item active until its successor takes over.
