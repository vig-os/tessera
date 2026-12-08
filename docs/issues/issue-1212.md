---
type: issue
state: open
created: 2026-12-07T23:02:28Z
updated: 2026-12-07T23:02:28Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1212
comments: 0
labels: feature, post-mvp
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:33.419Z
---

# [Issue 1212]: [ADR-0072 step J10: Full byte/latency/index/replay/growth proof and public contract](https://github.com/vig-os/tessera/issues/1212)

Implements ADR-0072 (`docs/adr/0072-commit-log-journal.md`, Accepted 2026-12-07, owner decisions O1=A, O2=A, O3=A and budget option B), plan step **J10**. The ADR's plan table and the sections it cites are the spec.

- **Change:** Full byte/latency/index/replay/growth proof and public contract
- **Depends on:** J9; #911
- **Maps to ADR-0070 step:** P15–P16
- **Cap:** 350 changed lines, including tests and docs. Hand-written lines count; generated files sit in their own commit, and every commit builds `--locked`. If it grows past the cap, report `BLOCKED: propose split`.
- **Acceptance:** the gates the ADR names for J10. Each proof is a test that fails without the change.

Parent: #905. Related: #944, ADR-0070 draft PR #1160.

Refs: #905
