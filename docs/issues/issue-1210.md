---
type: issue
state: open
created: 2026-12-07T23:02:24Z
updated: 2026-12-07T23:02:24Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1210
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:34.476Z
---

# [Issue 1210]: [ADR-0072 step J-G: Revision-aware guarded trim/old-root reclamation fixtures](https://github.com/vig-os/tessera/issues/1210)

Implements ADR-0072 (`docs/adr/0072-commit-log-journal.md`, Accepted 2026-12-07, owner decisions O1=A, O2=A, O3=A and budget option B), plan step **J-G**. The ADR's plan table and the sections it cites are the spec.

- **Change:** Revision-aware guarded trim/old-root reclamation fixtures
- **Depends on:** J8; J-R2; P11 machinery
- **Maps to ADR-0070 step:** P11
- **Cap:** 400 changed lines, including tests and docs. Hand-written lines count; generated files sit in their own commit, and every commit builds `--locked`. If it grows past the cap, report `BLOCKED: propose split`.
- **Acceptance:** the gates the ADR names for J-G. Each proof is a test that fails without the change.

Parent: #905. Related: #944, ADR-0070 draft PR #1160.

Refs: #905
