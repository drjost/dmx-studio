---
name: sdd-architecture
description: Use for arc42 design changes to components, data or interfaces.
---

# Design the architecture

1. Read only what the change needs: the affected items via
   `python tools/sdd_trace.py show <ID>`, and the matching sections of
   `docs/architecture.adoc` (search for headings).
2. Update the sections the change touches; read
   [references/arc42.md](references/arc42.md) if unsure where content goes:
   - new component or responsibility → Building block view
   - new interaction or story flow → Runtime view
   - new technology or pattern → Solution strategy + ADR
   - NFR → Quality requirements as a scenario
3. Link every extended requirement from the affected design section in
   `docs/architecture.adoc` (e.g. `realises <<FR-003>>`). Explain the
   design or why it already meets the requirement. Risk links are separate.
4. Diagrams: small (≤ 12 nodes) PlantUML or Mermaid blocks, context diagram
   first. Keep the source in the `.adoc` file.
5. Record material design decisions via `sdd-decision` and link the ADR.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
gate: the person accepts the proposed ADRs; then `sdd-tests`.

## Gotchas

- An empty section is fine; a stale one is not. Delete outdated text.
- Do not design for requirements that do not exist yet; add a risk instead.
