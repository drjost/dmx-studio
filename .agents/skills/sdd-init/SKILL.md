---
name: sdd-init
description: Set up a project from this template - constitution, language profile, ADRs. Use when starting a project or choosing a language.
---

# Initialise the project

Progress:
- [ ] 1. Ask, in one message, only what is missing: project name, one-sentence
      purpose, language profile (`python tools/sdd_profile.py list`), changes
      to the default quality targets.
- [ ] 2. Fill *Project* and *Quality targets* in `docs/constitution.adoc`.
      Keep the principles unless the person asks to change them.
- [ ] 3. Apply the profile:
      `python tools/sdd_profile.py apply <profile>`, then `run setup`, `run test`.
- [ ] 4. Offer to rename the placeholder package (`app` / `App`) to the project name.
- [ ] 5. Record the profile choice with `sdd-decision`.
- [ ] 5a. Empty the template's own entries under *Unreleased* in
      `CHANGELOG.adoc`, set the version in the profile's build file to
      `0.1.0`, and replace `@drjost` in `.github/CODEOWNERS` with the
      project's owners.
- [ ] 6. Validate: `python tools/sdd_validate.py`, `python tools/sdd_trace.py matrix`.

## Finish

Run `python tools/sdd_check.py` and report as in AGENTS.md *Finish*. Usual next step:
`sdd-stakeholders`. Ask the person to confirm the profile ADR.

## Gotchas

- `apply` never overwrites existing files; it prints `keep` for them.
- The profile choice is stored in `.sdd/profile`; commit it, CI reads it.
