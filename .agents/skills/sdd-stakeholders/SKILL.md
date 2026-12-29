---
name: sdd-stakeholders
description: Use to identify stakeholders and needs for a new idea.
---

# Capture stakeholders and needs

Needs describe problems and goals in the stakeholder's words, never solutions.

1. Read the headings of `docs/spec/stakeholders.adoc` and *Project* in
   `docs/constitution.adoc`. Do not read more.
2. Propose missing stakeholders (users by role, operators, buyers,
   maintainers, security, legal, neighbouring systems) and have the person
   confirm the list. For hard cases read
   [references/elicitation.md](references/elicitation.md).
3. Capture initial input directly as draft needs. Group discovery prompts
   by stakeholder, up to five at a time. Route unresolved product rules
   about an item through `sdd-clarify`.
4. Write items with free IDs (`python tools/sdd_trace.py next-id NEED`); copy
   the format from [assets/items.adoc](assets/items.adoc).
5. Fill *Business context* if it is empty.
6. Validate the drafts. Group eligible needs in one request. For each
   explicitly approved ID set `Status:: approved` and add
   `Approved by:: <name>, <YYYY-MM-DD>`. Delegates hand off instead.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
gate: the person reviews the draft needs and approves them; then `sdd-requirements`.

## Gotchas

- A need that names a technology ("add a dashboard") is a solution: ask
  *why* until the goal appears, and write that.
- One need = one goal. Split "and" needs.
