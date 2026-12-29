---
name: sdd-status
description: Use for progress, coverage, blockers and next steps.
---

# Report status

1. Run `python tools/sdd_check.py --ci` for a read-only summary. Use
   `python tools/sdd_trace.py next --limit 3` for additional steps if needed.
2. Read `python tools/sdd_trace.py summary` for active counts and gaps.
   Distinguish trace evidence from passing tests. Inspect the risk section
   in `docs/architecture.adoc` for open high risks.
3. Use `--done <IDs>` only for missing details. Report progress, reasons
   for blockers and up to three next steps in ten lines or less.
