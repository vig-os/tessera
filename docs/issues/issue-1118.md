---
type: issue
state: open
created: 2026-12-07T00:03:53Z
updated: 2026-12-07T00:08:47Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1118
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:58.570Z
---

# [Issue 1118]: [ADR-0070 step P2: Framed domain record, sequence/length/hash validation and corruption tests](https://github.com/vig-os/tessera/issues/1118)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P2**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1117 (ADR-0070 step P1); #905 encoding
- **Acceptance proof:** Framed domain record, sequence/length/hash validation and corruption tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
