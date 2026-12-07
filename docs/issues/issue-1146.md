---
type: issue
state: open
created: 2026-12-07T00:05:33Z
updated: 2026-12-07T00:09:39Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1146
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:43.290Z
---

# [Issue 1146]: [ADR-0071 step S14: Forced-spill hybrid/replay oracle and budget/run-boundary matrix](https://github.com/vig-os/tessera/issues/1146)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S14**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1141 (ADR-0071 step S9), #1142 (ADR-0071 step S10), #1143 (ADR-0071 step S11), #1144 (ADR-0071 step S12), #1145 (ADR-0071 step S13)
- **Acceptance proof:** Forced-spill hybrid/replay oracle and budget/run-boundary matrix. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
