## Decision and rationale

<!-- What changes and why, in two or three sentences. -->

## Traceability

- Process and reason: <!-- minimal / standard / extended. Link risk and design for extended work. -->

- Requirements / stories: <!-- e.g. FR-012, US-004 -->
<!-- For replacements, list old ID → new ID, the ADR, affected stories,
     tests and code. Explain how each dependant was migrated or retired
     and which shared behaviour was preserved. -->
- Decisions: <!-- e.g. ADR-0007, or "none" -->

## Risks

<!-- What could go wrong, and what limits it. "None" is a valid answer. -->

## Verification

<!-- How it was verified: tests added, manual checks. -->

- [ ] Independent tester, failing test and approved baseline commit recorded
- [ ] Implementation diff passed `sdd_quality.py guard <baseline>` before status changes
- [ ] Independent Strong reviewer, actual model, reviewed revision and resolved blockers recorded

Definition of done (`docs/constitution.adoc`):

- [ ] `python tools/sdd_check.py --code` passed on the final revision. Confirm all completed IDs with `python tools/sdd_check.py --done <IDs>` (DOD-1 to DOD-6).
- [ ] DOD-7: architecture and ADRs describe the design as built
