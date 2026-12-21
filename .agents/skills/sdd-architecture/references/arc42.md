# arc42 sections and ISO/IEC/IEEE 42010 concepts

arc42 (CC BY-SA 4.0, arc42.org) gives the structure; ISO/IEC/IEEE 42010
gives the vocabulary: stakeholders have **concerns**, an architecture
description answers them through **views**, each governed by a **viewpoint**.

| # | Section | Answers | 42010 view |
| --- | --- | --- | --- |
| 1 | Introduction and goals | What and why; top quality goals | concerns |
| 2 | Constraints | What we cannot change | – |
| 3 | Context and scope | Boundary, users, neighbouring systems | context view |
| 4 | Solution strategy | Key technology and structure decisions | – |
| 5 | Building block view | Static decomposition, responsibilities | logical / module view |
| 6 | Runtime view | Important scenarios as sequences | behaviour view |
| 7 | Deployment view | Infrastructure, environments | deployment view |
| 8 | Crosscutting concepts | Logging, security, errors, persistence | – |
| 9 | Architecture decisions | Important ADRs | rationale |
| 10 | Quality requirements | Quality tree, scenarios | concerns → NFRs |
| 11 | Risks and technical debt | What could hurt us | – |
| 12 | Glossary | Domain terms | – |

Quality scenario format (section 10): *source → stimulus → artefact →
environment → response → measure*, linked to its NFR ID.
