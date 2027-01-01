---
name: sdd-clarify
description: Use when product gaps or open questions need answers.
---

# Clarify before building

1. Collect candidates, cheapest first:
   - open `Q-` items in `docs/spec/questions.adoc` (`sdd_trace.py next` lists them)
   - `python tools/sdd_validate.py spec` warnings (ambiguous terms, NFRs without numbers)
   - for the items in scope (`sdd_trace.py show <ID>`): missing error cases,
     undefined terms, limits (size, time, count), roles and permissions,
     contradictions between two items
2. Log only unresolved questions that affect needs, behaviour, constraints
   or acceptance. Reuse an existing Q if applicable. Link a new question
   to the affected item before asking. Use a `[#Q-NNN]` item in
   `docs/spec/questions.adoc` with `Status:: open`, `Traces to::`, `Asked::
   <date>, <who asks>` and `Recommended::` (ID: `sdd_trace.py next-id Q`;
   format: [assets/question.adoc](assets/question.adoc)).
3. Group related questions, up to five per round, by impact. Give one
   recommendation per Q-ID. Separate approval requests from factual
   questions. Record approvals directly on the named items.
4. Apply each answer where it belongs:
   - a fact → edit drafts directly. For approved or implemented behaviour,
     use `sdd-change` and link the answer to the replacement
   - an assumption, trade-off or scope cut → ADR via `sdd-decision`
   - a new term → one `|Term |Meaning` row in the arc42 glossary in
     `docs/architecture.adoc`. Qualify overloaded names. Trace any
     behavioural invariant to a requirement and test its boundary
5. Complete the Q item: `Status:: answered`, `Answer::`, `Answered by::
   <name>, <date>` (the person, not you), `Applied in::` the item(s) changed
   in step 4. Never delete a question; one that no longer matters becomes
   `Status:: obsolete`.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
Follow `next` for resolved items. List open Q-IDs and the work they block.

## Gotchas

- Leave unanswered Q items open. A recommendation never grants consent.
- Route design decisions directly to `sdd-decision`. Keep coordination in
  chat. Follow established technical conventions without asking.
- A product question remains a Q item even when asked in chat.
- Stop after two rounds and continue with what is clear; leave the rest as
  open questions so approved items are not blocked by unrelated ones.
