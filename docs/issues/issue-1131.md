---
type: issue
state: open
created: 2026-12-07T00:04:39Z
updated: 2026-12-07T00:09:11Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1131
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:51.705Z
---

# [Issue 1131]: [ADR-0070 step P15: Commit/replay/cut costs and session growth on reference storage](https://github.com/vig-os/tessera/issues/1131)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P15**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1130 (ADR-0070 step P14); #905/#911
- **Acceptance proof:** Commit/replay/cut costs and session growth on reference storage. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
