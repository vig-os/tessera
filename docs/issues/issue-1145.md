---
type: issue
state: open
created: 2026-12-07T00:05:29Z
updated: 2026-12-07T00:09:37Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1145
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:43.868Z
---

# [Issue 1145]: [ADR-0071 step S13: DataFusion verified spill and SUM/AVG/MIN/MAX adapters](https://github.com/vig-os/tessera/issues/1145)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S13**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1138 (ADR-0071 step S6), #1139 (ADR-0071 step S7), #1140 (ADR-0071 step S8); #1107 (ADR-0069 step 10)
- **Acceptance proof:** DataFusion verified spill and SUM/AVG/MIN/MAX adapters. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
