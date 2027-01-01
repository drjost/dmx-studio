---
name: sdd-stories
description: Use to derive stories and Given/When/Then criteria.
---

# Write user stories

1. Use the `stories` step in `python tools/sdd_trace.py next`. Cover standard
   FRs and all extended requirements. Preserve linked stories for minimal
   work and repair missing acceptance criteria in place on drafts.
2. Group requirements that one user action delivers into one story. A story
   fits in one pull request and demonstrates one outcome across the
   necessary layers. Split by behaviour. Record only genuine prerequisites
   as `Blocked by:: <<US-001>>, <<US-002>>`. Check for cycles and shared
   work. Use optional Out of scope notes for agreed exclusions. Route
   scope decisions through `sdd-decision`.
3. Copy [assets/story.adoc](assets/story.adoc) to
   `docs/spec/stories/US-NNN-short-title.adoc`
   (`python tools/sdd_trace.py next-id US`) and fill it.
4. Acceptance criteria: 2 to 6, each observable; cover the normal case, an
   edge case and the error case. Each becomes at least one test.
5. The finish check regenerates the include list. Group story review
   with the related requirement approval when possible.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-risk` and `sdd-architecture` for extended work or relevant impacts, otherwise `sdd-tests`.

## Gotchas

- New story files only appear in the rendered spec after `matrix` regenerated
  `docs/spec/stories/_index.adoc`.
- A criterion like "works correctly" cannot be tested; name the result.
