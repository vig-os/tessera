---
type: issue
state: open
created: 2026-12-07T23:02:15Z
updated: 2026-12-07T23:02:15Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1205
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:37.167Z
---

# [Issue 1205]: [ADR-0072 step J6: Replay/header/tail/EIO/registration/duplicate-ID integration](https://github.com/vig-os/tessera/issues/1205)

Implements ADR-0072 (`docs/adr/0072-commit-log-journal.md`, Accepted 2026-12-07, owner decisions O1=A, O2=A, O3=A and budget option B), plan step **J6**. The ADR's plan table and the sections it cites are the spec.

- **Change:** Replay/header/tail/EIO/registration/duplicate-ID integration
- **Depends on:** J5; J-E; P6 machinery
- **Maps to ADR-0070 step:** P6
- **Cap:** 400 changed lines, including tests and docs. Hand-written lines count; generated files sit in their own commit, and every commit builds `--locked`. If it grows past the cap, report `BLOCKED: propose split`.
- **Acceptance:** the gates the ADR names for J6. Each proof is a test that fails without the change.

Parent: #905. Related: #944, ADR-0070 draft PR #1160.

Refs: #905
