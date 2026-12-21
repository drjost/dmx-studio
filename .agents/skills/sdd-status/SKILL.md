---
name: sdd-status
description: Report status - counts, coverage, open questions, risks, definition of done, next steps. Use when asked about status, progress or what is next.
---

# Report status

1. Run `python tools/sdd_check.py` and `python tools/sdd_trace.py next`;
   use their counts, warnings and open steps.
2. From `docs/traceability.adoc` (after `python tools/sdd_trace.py matrix`):
   requirements per status, requirements without tests or code, needs
   without requirements.
3. Definition of done: `python tools/sdd_check.py --done` (all implemented
   items); report how many meet it and the gaps.
4. Count open `Q-` items (`Status:: open`) and open high risks in `docs/architecture.adoc`.
5. Report in at most 10 lines: done, in progress, blocked (with reason), and
   the next 1 to 3 steps with the skill to use.
