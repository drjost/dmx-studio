---
name: sdd-init
description: Use when starting a project or choosing a language profile.
---

# Initialise a new project

1. Ask together for missing project name, purpose, profile, owners and
   changes to quality targets. List profiles with `python tools/sdd_profile.py list`.
2. Run `python tools/sdd_init.py <profile> --name "..." --purpose "..."`.
   Repeat `--owner @user` or `--owner @org/team` for confirmed owners only.
   If a file differs, preserve it and resolve the conflict before retrying.
   Existing projects use the upstream migration guide, never a fresh init.
3. Review quality targets and license with the person. Retain original
   notices. Offer to rename the placeholder package. Run
   `python tools/sdd_profile.py run setup` and follow AGENTS.md Finish
   including the smoke test. Commit setup separately.
4. Continue with `sdd-stakeholders`. Record material project decisions via
   `sdd-decision` when made. Never approve a choice or seed project items.
