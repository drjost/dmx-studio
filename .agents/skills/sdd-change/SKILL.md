---
name: sdd-change
description: Use when replacing approved behaviour and migrating dependants.
---

# Handle a change request

1. Read the current item with `python tools/sdd_trace.py show <ID>`. If the
   implementation violates an unchanged requirement, use `sdd-bugfix`.
   Edit a draft in place. For new needs start with `sdd-stakeholders`.
2. Before editing, run `python tools/sdd_trace.py impact <old-ID>`. Save
   the result for review. Check shared stories and tests for other IDs,
   and inspect callers and interfaces that markers may miss. Summarise
   what stays, what changes, what retires, and compatibility risks.
3. After agreement on scope, keep the current requirement and its tests
   active. Add a draft with a fresh ID that traces to the same need. Apply
   the selected process and rerun risk and design review for extended work. Record
   the replacement and rationale in an ADR linking both IDs (`sdd-decision`).
   A proposed ADR can block DOD-6 on the old item. Report that gate.
4. Draft successor stories for affected approved or implemented stories.
   Carry forward every still-applicable requirement and acceptance criterion.
   Update draft links. Review manual cases, questions, architecture and
   risks. Keep historical decisions and answered questions intact.
5. Write tests for the changed behaviour under the new IDs (`sdd-tests`).
   Confirm the old tests still pass. Resolve open questions, obtain named
   approval for the replacement and resolve relevant decision gates.
   Check `python tools/sdd_check.py --ready <ID>` on the successor story
   or standalone requirement.
6. In the same change, implement the replacement, update or retire the
   superseded expectations and mark the old items `Status:: obsolete`.
   Preserve unaffected tests. Change each marker only after checking what
   its code or test now does. Remove behaviour that no active requirement
   supports. Record the old and new IDs in the changelog.
7. Run `impact` again on both IDs. Compare with step 2. Account for each
   former dependant, including active tests, code and shared requirements.
   Explain any remaining historical links in the pull request.

## Finish

Follow AGENTS.md *Finish* once for the current state. Batch completed IDs
with `python tools/sdd_check.py --done <IDs>`. Before approval, report the
pending gate and expected failures. After migration, use `sdd-review`.
