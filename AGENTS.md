# AGENTS.md

Use `.agents/skills/sdd-*/` per step. Start with `sdd-orchestrate` if unsure.
Paths and process: `docs/process.adoc` (read on demand). For changes to
`tools/`, add tests and run `python -m unittest discover -s tools/tests`.

## Projects

- Select minimal, standard (default) or extended by impact. Honour human
  overrides. Require human approval for needs, requirements, scope/design
  ADRs, dependencies, merges and releases. Record explicit approvals as
  `Approved by:: <name>, <date>`. Never invent names.
- Log product gaps in `docs/spec/questions.adoc` before asking in groups.
  Use ADRs for material choices, chat for coordination. Own routine details.
- Implement approved requirements only, after independent failing tests.
  Require independent Strong review. Keep IDs for regressions (`sdd-bugfix`).
  Never delete or renumber IDs. Mark obsolete and replace. Never edit
  generated `traceability.adoc` or `_index.adoc`.
- Read scoped items via `python tools/sdd_trace.py show <ID>` or
  `python tools/sdd_context.py <ID> --skill implement`. Mark tests and code
  with `@req FR-012`. Follow skill formats.

## Finish

Run `python tools/sdd_check.py` once per state. Add `--code` for changes to
code, tests, dependencies or config. Reuse unchanged results within task.
Batch `--done <IDs>`. Preserve expected red tests until implementation.
Fix other in-scope failures. Report IDs, files, blockers and Next.
Conventional Commits with `Refs: FR-012` in body and `!` for breaking changes.
