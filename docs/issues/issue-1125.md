---
type: issue
state: open
created: 2026-12-07T00:04:18Z
updated: 2026-12-07T00:09:00Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1125
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:54.833Z
---

# [Issue 1125]: [ADR-0070 step P9: Tessera-owned committed memory/source adapter, accounted lifetimes](https://github.com/vig-os/tessera/issues/1125)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P9**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1124 (ADR-0070 step P8); #910; #1133 (ADR-0071 step S1), #1134 (ADR-0071 step S2), #1135 (ADR-0071 step S3), #1136 (ADR-0071 step S4)
- **Acceptance proof:** Tessera-owned committed memory/source adapter, accounted lifetimes. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
