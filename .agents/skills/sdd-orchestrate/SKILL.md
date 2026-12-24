---
name: sdd-orchestrate
description: Drive the workflow - read `sdd_trace.py next`, run or delegate skills by role, stop at human gates. Use to continue, automate or when unsure what is next.
---

# Orchestrate the workflow

The orchestrator plans and delegates; the skills do the work. Phases, their
order, skill, role and parallelism are in `.sdd/workflow.toml`.

## Loop

1. Run `python tools/sdd_trace.py next` (`--json` for scripts). Each line is
   a phase with open work, in workflow order.
2. Take the first step that is not a human gate and does not depend on an
   open gate before it (needs → requirements, requirements → implement).
3. Run its skill yourself, or delegate it to the sub-agent named by `role`
   (definitions in `.agents/roles/`), on the model for its tier (see
   *Model per task*). Before `implement`, run
   `python tools/sdd_check.py --ready <ID>`; after it, `--done <ID> --code`.
   Accept a hand-off only when that says *met*; otherwise send the gaps back.
   Give the sub-agent only the phase, the skill and the item IDs; it reads items with `sdd_trace.py show <ID>`.
4. Require a hand-off note in the format of `assets/handoff.md` as the
   sub-agent's final answer. Check it: `Checks` all pass, IDs exist.
5. Run `python tools/sdd_validate.py` and `python tools/sdd_trace.py check`,
   then commit (Conventional Commits, `Refs:` with the IDs).
6. Repeat until only human gates or nothing is left.
7. Report to the person: what was done (from the hand-off notes), the gates
   waiting for them with the item IDs, and open questions by Q-ID. Stop.

## Model per task

`next` shows a tier per step: `light`, `standard`, `strong` or `by-task`.
`python tools/sdd_skills.py models` lists the tier of every skill and the
model names per tool. Pass the model when you delegate; without a name for
your tool, use its default. Read `references/models.md` before you delegate
`by-task` work (implement, bugfix) or when a hand-off still has gaps after
one rework: the next tier takes over.

## Questions and approvals are recorded

- Every question to the person is a Q item in `docs/spec/questions.adoc`
  before it is asked (`sdd-clarify` step 2), also when you ask it yourself.
  Sub-agents do not ask the person: they list questions under `Open`, and
  you log and ask them.
- When the person passes a gate, record who and when: `Approved by:: <name>,
  <date>` on needs and requirements, `:decision-makers:` on ADRs. Never
  write a name the person did not give.

## Human gates

Never pass a gate yourself. A gate is a `HUMAN GATE` line from `next`, or
any step listed under "Ask a person before" in `AGENTS.md`: approving needs
or requirements, accepting ADRs that change scope or architecture, adding
dependencies, merging, releasing. Work on other steps may continue while a
gate waits, as long as it does not depend on that gate.

## Parallel work

Phases with `parallel = true` (tests, implement) show units per user story.
Run independent units in parallel only if your tool supports sub-agents or
separate sessions. Read `references/parallel.md` before the first fan-out.

## Phases without detection

`next` cannot see the need for risk analysis, architecture, review and
release. Run `sdd-risk` and `sdd-architecture` before implementing a story
that adds components, interfaces, data stores, personal data or external
access; `sdd-review` before a merge; `sdd-release` only when asked.

## Gotchas

- `next` lists what is open, not what is allowed: a draft requirement shows
  up under `tests` and `stories`, but never start `implement` for it.
- Sub-agents do not share your context. Everything they need must be in the
  task: phase, skill, IDs, branch, tier, and the hand-off format.
- Do not let two sub-agents create IDs at the same time; reserve them first
  (see `references/parallel.md`).
