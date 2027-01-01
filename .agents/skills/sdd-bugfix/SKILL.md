---
name: sdd-bugfix
description: Use for regressions against implemented requirements.
---

# Fix a bug

1. Reproduce it. For intermittent or complex failures use the
   [diagnosis guide](references/diagnosis.md). Note the exact steps and expected versus actual result.
2. Find the requirement it violates (search spec and `@req` markers).
   - Found: retain the ID and its process. For a local regression use
     the minimal workflow without drafting a new story. Check critical
     impacts with `sdd-risk` and `sdd-architecture`.
   - Not found: the spec has a gap. Add a requirement via `sdd-requirements`
     (fast lane) and have the person approve it.
   - The spec itself is wrong: use `sdd-change`.
3. Have an independent tester reproduce the failure with a marked regression
   test. Commit the approved baseline and select a tier via `sdd-orchestrate`.
   Read `python tools/sdd_context.py <ID> --skill bugfix`.
4. Make the smallest fix. Run `python tools/sdd_check.py --code` once
   on the final code. Confirm the regression and existing tests pass.
5. Run `python tools/sdd_quality.py guard <baseline>`, commit code separately
   and hand off the passing fix, ID and suggested changelog
   entry to the orchestrator, who completes steps 6 and 7.
6. Add a *Fixed* line with the requirement ID to `CHANGELOG.adoc` under
   *Unreleased*.
7. Refresh the spec check with `python tools/sdd_check.py`. Confirm
   `python tools/sdd_check.py --done <requirement ID>` says *met*.

## Finish

Report the checks above per AGENTS.md *Finish*. Continue with `sdd-review`.

## Gotchas

- Never fix without a failing test first; it is the proof the bug existed.
- If the same kind of bug can recur, add a check or rule (fix the system).
