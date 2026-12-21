---
name: sdd-architecture
description: Design or update the arc42 architecture and record choices as ADRs. Use before a story adds components, interfaces, data stores or technology.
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
3. Reference IDs as cross references (`realises <<FR-003>>`).
4. Diagrams: small (≤ 12 nodes) PlantUML or Mermaid blocks, context diagram
   first. Keep the source in the `.adoc` file.
5. Every choice between real options → `sdd-decision`; link the ADR.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
gate: the person accepts the proposed ADRs; then `sdd-tests`.

## Gotchas

- An empty section is fine; a stale one is not. Delete outdated text.
- Do not design for requirements that do not exist yet; add a risk instead.
