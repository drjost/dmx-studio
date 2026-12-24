# Model tier per task

Read before delegating `by-task` work (implement, bugfix) and before raising
a tier. Tiers and model names are in `.sdd/workflow.toml`; this file names
no model.

## Pick the tier

Check `strong` first, then `light`; everything else is `standard`. Name the
criterion that decided in the task text.

| Tier | Implement | Bug fix |
|---|---|---|
| strong | any of: security or personal data; concurrency; data migration; a performance NFR; a public interface changes; more than one building block changes | any of: not reproducible every time; crosses building blocks; security or data loss; an earlier fix failed |
| light | all of: one requirement; existing files in one building block; the tests cover every acceptance criterion; no new dependency | all of: reproducible; the cause is known; the fix stays in one function or file |
| standard | the rest | the rest, e.g. reproducible with unknown cause |

If a bug turns out to be a gap or an error in the spec, stop the fix:
`sdd-requirements` and `sdd-change` run on their own tier.

## Raise the tier

1. The checks fail or `sdd_check.py --done <ID> --code` reports gaps: send
   them back once, on the same tier.
2. Still gaps: start a new sub-agent one tier higher (light, standard,
   strong) with the same task, the branch and the open gaps. Do not resume
   the old one; it may keep its model.
3. Gaps on `strong`: stop and report to the person. A stronger model does
   not repair an unclear requirement; consider `sdd-clarify`.

Do not raise the tier for a missing approval, an open question or a missing
tool: a model cannot fix those.

## Pass the model

- Tool takes a model per call: pass the name from `[models.<tool>]`.
- Tool only reads the agent file: the role's fallback tier applies. If the
  task needs a higher tier, run it in a session on that model or tell the person.
- No sub-agents: work in the session's model and tell the person when a step
  needs a higher tier than that.

## Learn

The hand-off's `Tier` line shows what ran where. If one skill is raised
often, propose a higher tier for it in `.sdd/workflow.toml`.
