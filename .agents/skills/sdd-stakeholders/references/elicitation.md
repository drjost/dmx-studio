# Elicitation reference

Summary of the stakeholder requirements content of ISO/IEC/IEEE 29148 (StRS),
in our own words.

## What the StRS covers

- Business purpose, scope, business model and environment
- Stakeholders and their concerns
- Business processes and operational scenarios
- Operational policies, rules and constraints (legal, organisational)
- Operational quality expectations (how good, how fast, how safe)
- Project constraints (budget, schedule, existing systems)

Our template maps these to: Stakeholders, Business context, Needs.

## Stakeholder checklist

End users (by role), buyers or sponsors, operators and support, developers
and maintainers, security and data protection, legal and compliance,
neighbouring systems and their owners, people affected but not using it.

## Question patterns

- "Walk me through the last time you did X. What was annoying?"
- "What would make this a success in six months? How would you measure it?"
- "What must never happen?" (leads to safety, security, reliability needs)
- "Who else is affected if this changes?"
- "Which existing system, rule or deadline constrains this?"

## Good need, bad need

- Good: "The operator needs to see failed jobs within minutes so that
  customers are not affected for long."
- Bad (solution): "Add a Grafana dashboard." → ask *why* until the goal
  appears, then write that.
