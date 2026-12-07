---
type: issue
state: open
created: 2026-12-07T00:04:28Z
updated: 2026-12-07T00:09:05Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1128
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:53.250Z
---

# [Issue 1128]: [ADR-0070 step P12: Rendezvous/handshake, nonblocking startup fence and stale-token tests](https://github.com/vig-os/tessera/issues/1128)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P12**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1124 (ADR-0070 step P8), #1125 (ADR-0070 step P9), #1126 (ADR-0070 step P10), #1127 (ADR-0070 step P11)
- **Acceptance proof:** Rendezvous/handshake, nonblocking startup fence and stale-token tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
