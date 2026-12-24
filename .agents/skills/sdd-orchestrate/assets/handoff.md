## Hand-off: <phase> <item IDs>

Result:: done | partial | blocked
Branch:: <branch or "main">
Tier:: <tier and model from the task, e.g. "light (haiku)"; add "raised from <tier>" if so>
Changed:: <files, one per line or comma separated>
Items:: <ID: new status>, e.g. FR-003: draft (new), US-002: draft
Checks:: sdd_validate <pass/fail>, sdd_trace check <pass/fail>, tests <pass/fail/not run>
Decisions:: <ADR-NNNN (proposed)> or "none"; choices still to record: <one line each>
Open:: <questions for the person (new ones as text, logged ones as Q-NNN), blockers, or "none">
Next:: <the step this unblocks, e.g. "implement US-002">
