# STRIDE threat checklist

Walk each element (process, data store, data flow, external entity) that
crosses a trust boundary.

| Threat | Property violated | Ask | Typical mitigation |
| --- | --- | --- | --- |
| Spoofing | authenticity | Can someone pretend to be a user or service? | authentication, mTLS, signed tokens |
| Tampering | integrity | Can data be changed in transit or at rest? | TLS, signatures, checksums, input validation |
| Repudiation | non-repudiation, accountability | Can someone deny an action? | audit log with user, time, action |
| Information disclosure | confidentiality | Can data leak (logs, errors, backups)? | encryption, least privilege, no secrets in logs |
| Denial of service | availability | Can someone exhaust resources? | rate limits, quotas, timeouts, size limits |
| Elevation of privilege | authorisation | Can a user do more than allowed? | role checks on every action, deny by default |

Also check: secrets handling, dependency vulnerabilities (SBOM, scanning),
personal data (GDPR: purpose, retention, deletion).

Risk process after ISO 31000: identify → analyse (likelihood, impact) →
evaluate (accept or treat) → treat (mitigate, avoid, transfer, accept) →
monitor (review at each release).
