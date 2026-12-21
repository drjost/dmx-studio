# EARS: Easy Approach to Requirements Syntax

One requirement = one sentence = one "shall". Pick the pattern by what
triggers the behaviour.

| Pattern | Template | Example |
| --- | --- | --- |
| Ubiquitous | The <system> shall <response>. | The system shall store all timestamps in UTC. |
| Event-driven | When <trigger>, the <system> shall <response>. | When a payment fails, the system shall notify the customer within 1 minute. |
| State-driven | While <state>, the <system> shall <response>. | While in maintenance mode, the system shall reject write requests with HTTP 503. |
| Unwanted behaviour | If <condition>, then the <system> shall <response>. | If the database is unreachable, then the system shall retry 3 times with exponential back-off. |
| Optional feature | Where <feature is included>, the <system> shall <response>. | Where SSO is enabled, the system shall redirect users to the identity provider. |
| Complex | While <state>, when <trigger>, the <system> shall <response>. | While offline, when the user saves, the app shall queue the change locally. |

## Avoid

- Vague words: fast, easy, user-friendly, robust, flexible, etc. → give a number.
- "and/or", several "shall"s → split.
- Design in the requirement ("using Redis") unless it is a real constraint.
- Passive without actor ("data shall be exported") → name the system.
