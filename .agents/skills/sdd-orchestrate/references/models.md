# Route one task

Use `python tools/sdd_quality.py select <skill> <tool>`. Supply `--id` for a
story or requirement. For code, confirm readiness and DOR-5 on the clean
tester commit before passing `--red`. Save the SHA. Repeat `--available NAME`
for each model if the client exposes an inventory.

- `--risk critical` for security, privacy, trust boundaries, concurrency,
  migrations, performance constraints, public API changes, multiple
  components, intermittent bugs or a failed prior fix. Extended forces Strong.
- `--risk isolated` only for one local requirement with settled design,
  existing interfaces, complete automated criteria coverage, no dependency
  or complex logic. For bugs require a reproducible known cause in one
  file. Only Economy allows Light implementation.
- Otherwise use normal. Record the reason. Never downgrade. Verify actual
  availability and tier before delegating. Static role defaults may differ.
  Switch session or stop if insufficient. Keep tests and review independent.

Retry once at each tier, then escalate in a fresh context. Pass
`--baseline <tester-sha> --failures N` with total failures since selection.
Blocking review requires `--blocking` and immediate Strong. Reset failures
when raising the risk floor. After one Strong retry ask a person. Send spec
gaps to clarification or change control. Resolve missing approvals, test
errors or tooling with their owners before retrying.
