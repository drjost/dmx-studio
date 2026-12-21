---
name: sdd-implement
description: Implement approved, ready requirements until their tests pass, with @req markers. Use when asked to implement or code a feature here.
---

# Implement

Definition of ready: run `python tools/sdd_check.py --ready <US or FR ID>`.
If a criterion fails, stop and tell the person which one and which skill
fixes it. Confirm the manual ones yourself: the tests fail for the missing
behaviour (`python tools/sdd_profile.py run test`), and risks and
architecture were considered if the story adds components or data.

Steps:
1. Read the story and the relevant *Building block view* section only.
2. Write the smallest code that makes the failing tests pass. Follow the
   architecture; if it does not fit, stop and use `sdd-architecture` first.
3. Mark implementing functions or classes once: `@req FR-012` in a comment.
4. Loop until green: `python tools/sdd_profile.py run format`, `run lint`, `run test`.
5. Set the requirements to `Status:: implemented`, then run `sdd-verify`.
6. Add a line under *Unreleased* in `CHANGELOG.adoc` that names the story or
   requirement IDs.
7. Definition of done: `python tools/sdd_check.py --done <ID> --code`; fix
   until it says *met*, and name the manual criterion (DOD-7) in your answer.

## Finish

Run `python tools/sdd_check.py --code` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-verify`, then `sdd-review` and a pull request; the merge is the person's gate.

## Gotchas

- No code beyond the tests and requirements: no speculative options, no
  unrequested refactoring. Extra behaviour needs its own requirement.
- New dependencies need the person's approval and an ADR.
- If a test seems wrong, do not change it to pass: check the requirement,
  and ask.
