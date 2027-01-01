# Parallel work units

Read before delegating more than one unit at a time.

## Units and branches

- One unit = one user story with its requirements (as grouped by
  `sdd_trace.py next`). A requirement without a story is its own unit.
- One branch per unit, named `feat/US-NNN-short-name` (or `test/...` for
  the tests phase). With one checkout per sub-agent, use worktrees:
  `git worktree add ../wt-US-003 -b feat/US-003-export`.
- Treat units as candidates. Compare whole story scopes, including shared
  requirements, interfaces, fixtures, migrations and writable paths. Serialize
  conflicts even across phases. Give each worker a base SHA, owned paths,
  IDs and check command. Stop and report unexpected overlap.
- Confirm prerequisite changes are integrated on the assigned base. Refresh
  `next` after each merge and repeat readiness and red evidence on changed
  inputs. Never transfer approval or review evidence to changed behaviour.

## IDs and decisions

- IDs are assigned centrally. Before the fan-out, reserve IDs with
  `python tools/sdd_trace.py next-id <PREFIX>` and give each sub-agent its
  own numbers. Sub-agents never call `next-id` on a parallel branch.
- ADR numbers likewise: a sub-agent describes a choice in its hand-off note
  under `Decisions`; the orchestrator writes the ADRs one by one with
  `sdd-decision` before dependent work proceeds. Wait for human approval.

## Generated files

`docs/traceability.adoc` and the two `_index.adoc` files conflict when
parallel branches merge. Never resolve such a conflict by hand: take either
side, then run `python tools/sdd_trace.py matrix` and commit the result.

## Merging

Merge units one at a time after a person approves (merging is a human
gate). After each merge, rebase the remaining branches and run the checks
again before merging the next unit.
