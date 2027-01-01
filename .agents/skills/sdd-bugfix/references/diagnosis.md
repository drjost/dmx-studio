# Difficult regressions

1. Preserve a minimal failing example, command, revision and expected
   outcome. Redact secrets and personal data. For intermittent failures
   record the seed, timing and failures per run.
2. Reduce the input while keeping the same failure. Compare a known good
   revision in an isolated worktree if available.
3. Rank plausible causes. Predict an observation that distinguishes two
   causes, vary one factor and record the result. Remove temporary probes.
4. Confirm the cause by reversing the experiment. Report uncertainty if
   reproduction remains unreliable. Never weaken the expected result.
5. Give the independent tester the requirement and reproduction evidence.
   Resume the ordinary regression workflow with a failing behaviour test.
   Keep the experiment separate from the guarded implementation commit.
