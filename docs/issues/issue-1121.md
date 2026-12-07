---
type: issue
state: open
created: 2026-12-07T00:04:04Z
updated: 2026-12-07T00:08:53Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1121
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:56.963Z
---

# [Issue 1121]: [ADR-0070 step P5: Prepared catalog publication and memory reservation/replay fence](https://github.com/vig-os/tessera/issues/1121)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P5**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1120 (ADR-0070 step P4); #1133 (ADR-0071 step S1), #1134 (ADR-0071 step S2), #1135 (ADR-0071 step S3), #1136 (ADR-0071 step S4), #1137 (ADR-0071 step S5), #1138 (ADR-0071 step S6), #1139 (ADR-0071 step S7)
- **Acceptance proof:** Prepared catalog publication and memory reservation/replay fence. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
