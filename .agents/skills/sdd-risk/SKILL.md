---
name: sdd-risk
description: Use to assess risks, threats and mitigations before design.
---

# Analyse risks and threats

1. Scope: the stories or components in question (`sdd_trace.py show`), plus
   *Context and scope* in `docs/architecture.adoc`.
2. Identify risks: project risks (dependencies, unknown tech, people) and
   product risks. For anything with an interface, data store or trust
   boundary, walk STRIDE; read [references/stride.md](references/stride.md).
3. Rate likelihood and impact as low / medium / high. Keep only medium and high.
4. Add one row per risk to the table in *Risks and technical debt* of
   `docs/architecture.adoc`, with an ID `R-NN`. Link each extended
   requirement here using its actual cross reference, e.g. `<<FR-003>>`.
   If no material risk remains, document why with that link below the table.
5. Every high risk gets a mitigation that can be checked:
   - a new NFR (usually Quality:: security, reliability or safety) via `sdd-requirements`
   - a test via `sdd-tests`
   - or an accepted ADR that accepts the risk with a reason

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-architecture`; name high risks without a mitigation and the NFRs or ADRs you proposed for them.

## Gotchas

- "Use HTTPS" is a mitigation only if a requirement and a test enforce it.
- Accepting a risk is a decision for a person, not for the agent.
