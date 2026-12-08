---
type: issue
state: open
created: 2026-12-07T23:02:13Z
updated: 2026-12-07T23:02:13Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1204
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:37.641Z
---

# [Issue 1204]: [ADR-0072 step J5: Prepared catalog/reservation integration; no public source adapter](https://github.com/vig-os/tessera/issues/1204)

Implements ADR-0072 (`docs/adr/0072-commit-log-journal.md`, Accepted 2026-12-07, owner decisions O1=A, O2=A, O3=A and budget option B), plan step **J5**. The ADR's plan table and the sections it cites are the spec.

- **Change:** Prepared catalog/reservation integration; no public source adapter
- **Depends on:** J4; ADR-0071 S1–S7
- **Maps to ADR-0070 step:** P5
- **Cap:** 400 changed lines, including tests and docs. Hand-written lines count; generated files sit in their own commit, and every commit builds `--locked`. If it grows past the cap, report `BLOCKED: propose split`.
- **Acceptance:** the gates the ADR names for J5. Each proof is a test that fails without the change.

Parent: #905. Related: #944, ADR-0070 draft PR #1160.

Refs: #905
