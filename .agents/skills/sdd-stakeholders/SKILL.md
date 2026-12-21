---
name: sdd-stakeholders
description: Capture stakeholders (STK) and needs (NEED). Use at the start of a project or feature, or for a new idea or problem without a requirement.
---

# Capture stakeholders and needs

Needs describe problems and goals in the stakeholder's words, never solutions.

1. Read the headings of `docs/spec/stakeholders.adoc` and *Project* in
   `docs/constitution.adoc`. Do not read more.
2. Propose missing stakeholders (users by role, operators, buyers,
   maintainers, security, legal, neighbouring systems) and have the person
   confirm the list. For hard cases read
   [references/elicitation.md](references/elicitation.md).
3. Ask what each stakeholder needs and why: at most 5 questions per round,
   concrete scenarios over abstract wishes.
4. Write items with free IDs (`python tools/sdd_trace.py next-id NEED`); copy
   the format from [assets/items.adoc](assets/items.adoc).
5. Fill *Business context* if it is empty.
6. Validate: `python tools/sdd_validate.py spec` and fix findings.
7. Show the new needs; set `Status:: approved` only after the person agrees,
   and add `Approved by:: <name>, <YYYY-MM-DD>` with the person's name.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
gate: the person reviews the draft needs and approves them; then `sdd-requirements`.

## Gotchas

- A need that names a technology ("add a dashboard") is a solution: ask
  *why* until the goal appears, and write that.
- One need = one goal. Split "and" needs.
