# AGENTS.md

Tool-neutral rules for coding agents. Spec-anchored development: needs →
requirements → stories → tests → code. Load the matching skill in
`.agents/skills/sdd-*/` for each step; unsure what comes next, load
`sdd-orchestrate`. Paths and process: `docs/process.adoc` (read on demand).

## Hard rules

- Code only for requirements with `Status:: approved`.
- Never delete or renumber an ID; set `Status:: obsolete`, add a new one.
- Never edit generated files (`traceability.adoc`, `_index.adoc`).
- Choices between real options → ADR (`sdd-decision`).
- Questions to a person → `docs/spec/questions.adoc` first. Approvals name
  the person: `Approved by:: <name>, <date>`; never invent a name.
- Ask a person before: approving needs or requirements, accepting ADRs that
  change scope or architecture, adding dependencies, merging, releasing.

## Format

Items: `[#FR-012]` / `=== FR-012: Title` / `Status::` / `Traces to:: <<NEED-003>>`,
then one EARS sentence. Code and tests: comment `@req FR-012`.

## Commands (repository root)

```bash
python tools/sdd_trace.py show FR-012 --brief  # read items, never whole spec files
python tools/sdd_trace.py list FR --status draft
python tools/sdd_trace.py next                 # open work and human gates
python tools/sdd_check.py [--code]             # all checks; finish every task with it
```

## Finish (every skill, every change)

Run `sdd_check.py` (`--code` if code or tests changed), fix every failure,
never ask the person to run it. End your answer with what changed (IDs,
files) and the *Next* block it prints.

## Commits

Conventional Commits; `Refs: FR-012` in the body; `!` for breaking changes.
