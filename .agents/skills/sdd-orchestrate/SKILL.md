---
name: sdd-orchestrate
description: Use to plan or continue work, select a process and coordinate gates.
---

# Orchestrate on Strong

Explain the first match. Honour overrides. Reassess changes. Set
`Process::` on nonstandard drafts.

1. Extended for architecture, sensitive data, trust boundaries, migrations
   or critical behaviour. Require stories, risk and design review.
2. Minimal for local regressions or a small low-risk change to an approved
   need without new interfaces. Keep existing stories. Direct FR tests suffice.
3. Standard otherwise. Give each FR a story.

## Loop

1. Run `python tools/sdd_trace.py next --first --json`. Keep selected IDs
   in scope. Use `--limit N` to find independent units. Group eligible
   approval requests. Never cross gates or retry blocked steps. Continue
   independent work until only blockers or gates remain.
2. Resolve `python tools/sdd_quality.py select <skill> <tool>` per task.
   Read [routing](references/models.md) for code, risk and retries.
   Stop on unavailable tiers. Run or delegate the skill in a fresh context
   with IDs, process, role, branch, tier and [hand-off](assets/handoff.md).
   Check conflicts and reserve IDs per [parallel rules](references/parallel.md).
3. Use an independent tester. Commit approved baseline. Check
   `python tools/sdd_check.py --ready <ID>` per unit. Confirm DOR-5/6,
   including actual risks and design. Only testers hand off expected failures.
4. Verify evidence, run `python tools/sdd_quality.py guard <baseline>`
   and commit code separately. Update status and changelog, follow AGENTS.md
   Finish, check `--done <IDs>` and confirm DOD-7. Commit checked updates.
5. Require fresh independent Strong review before human merge approval.
   Record attempts. For optional metrics see `docs/quality.adoc` after
   acceptance or blockage. Release only on request.
