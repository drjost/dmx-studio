---
name: sdd-bugfix
description: Fix a bug - find the violated requirement, failing regression test, fix, definition of done. Use when a bug or failing behaviour is reported.
---

# Fix a bug

1. Reproduce it. Note the exact steps and expected versus actual result.
2. Find the requirement it violates (search spec and `@req` markers).
   - Found: the bug is a deviation from the spec.
   - Not found: the spec has a gap. Add a requirement via `sdd-requirements`
     (fast lane) and have the person approve it.
   - The spec itself is wrong: use `sdd-change`.
3. Write a regression test marked with the requirement ID; it must fail.
4. Fix with the smallest change; the test must pass, others stay green.
5. Add a *Fixed* line with the requirement ID to `CHANGELOG.adoc` under
   *Unreleased*.
6. Definition of done: `python tools/sdd_check.py --done <requirement ID> --code`
   must say *met*; fix what it reports.

## Finish

Run `python tools/sdd_check.py --code` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-review`; suggest a check or rule if the same kind of bug can recur.

## Gotchas

- Never fix without a failing test first; it is the proof the bug existed.
- If the same kind of bug can recur, add a check or rule (fix the system).
