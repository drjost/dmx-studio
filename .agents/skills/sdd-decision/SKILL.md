---
name: sdd-decision
description: Record a decision as a short MADR ADR. Use whenever a choice between options, an assumption or a trade-off is made.
---

# Record a decision

1. Number: `python tools/sdd_trace.py next-id ADR` → `ADR-0007` means
   `docs/decisions/0007-<title-with-dashes>.adoc`.
2. Copy `docs/decisions/adr-template.adoc`, replace `NNNN` in the anchor and
   title, and fill it briefly:
   - Title: problem and chosen solution in one line.
   - `Traces to::` the FR/NFR/ADR IDs it serves or supersedes.
   - Context: 2 to 3 sentences. Options: at least 2 (include "do nothing").
   - Outcome, consequences (good and bad), confirmation (how we notice violations).
   Delete optional sections you do not use; stay under 40 lines.
3. `:status:` is `proposed` until the person confirms, then `accepted` with
   the person's name in `:decision-makers:`.
   Superseding: set the old one to `superseded` and trace the new one to it.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
gate: the person accepts or rejects the ADR if it is `proposed`; list items to update if it supersedes another.
