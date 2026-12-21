---
name: sdd-clarify
description: Find and resolve ambiguities and open questions (Q items) with the person. Use before approving requirements or when questions are open.
---

# Clarify before building

1. Collect candidates, cheapest first:
   - open `Q-` items in `docs/spec/questions.adoc` (`sdd_trace.py next` lists them)
   - `python tools/sdd_validate.py spec` warnings (ambiguous terms, NFRs without numbers)
   - for the items in scope (`sdd_trace.py show <ID>`): missing error cases,
     undefined terms, limits (size, time, count), roles and permissions,
     contradictions between two items
2. Log every new question *before* asking it: a `[#Q-NNN]` item in
   `docs/spec/questions.adoc` with `Status:: open`, `Traces to::`, `Asked::
   <date>, <who asks>` and `Recommended::` (ID: `sdd_trace.py next-id Q`;
   format: [assets/question.adoc](assets/question.adoc)).
3. Ask the person at most 5 questions per round, by Q-ID, each with the
   recommended answer, ordered by impact. Prefer multiple choice.
4. Apply each answer where it belongs:
   - a fact → edit the requirement or story text
   - an assumption, trade-off or scope cut → ADR via `sdd-decision`
   - a new term → glossary in `docs/architecture.adoc`
5. Complete the Q item: `Status:: answered`, `Answer::`, `Answered by::
   <name>, <date>` (the person, not you), `Applied in::` the item(s) changed
   in step 4. Never delete a question; one that no longer matters becomes
   `Status:: obsolete`.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-stories` for items now clear; list the questions still open by Q-ID and whom they block.

## Gotchas

- Do not answer your own questions silently; an unconfirmed answer is an ADR
  with `:status: proposed`, and the Q item stays `open`.
- Questions asked in chat count too: log them, or the answer is lost.
- Stop after two rounds and continue with what is clear; leave the rest as
  open questions so approved items are not blocked by unrelated ones.
