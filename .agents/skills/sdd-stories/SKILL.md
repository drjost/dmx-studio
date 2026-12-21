---
name: sdd-stories
description: Write user stories with Given/When/Then criteria from requirements. Use when planning work or asked for stories or acceptance criteria.
---

# Write user stories

1. Find requirements without stories: `python tools/sdd_trace.py matrix`,
   then search `docs/traceability.adoc` for rows whose Stories column is `–`.
2. Group requirements that one user action delivers into one story. A story
   fits in one pull request; split it otherwise.
3. Copy [assets/story.adoc](assets/story.adoc) to
   `docs/spec/stories/US-NNN-short-title.adoc`
   (`python tools/sdd_trace.py next-id US`) and fill it.
4. Acceptance criteria: 2 to 6, each observable; cover the normal case, an
   edge case and the error case. Each becomes at least one test.
5. Regenerate the include list: `python tools/sdd_trace.py matrix`.
6. Validation loop: `python tools/sdd_validate.py spec` until clean.
7. Have the person confirm.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-risk` and `sdd-architecture` if a story adds components, data, interfaces or personal data; otherwise `sdd-tests`.

## Gotchas

- New story files only appear in the rendered spec after `matrix` regenerated
  `docs/spec/stories/_index.adoc`.
- A criterion like "works correctly" cannot be tested; name the result.
