---
type: issue
state: open
created: 2026-12-07T00:05:08Z
updated: 2026-12-07T00:09:25Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1139
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:47.171Z
---

# [Issue 1139]: [ADR-0071 step S7: Completion/cancellation/orphan cleanup and creation-crash tests](https://github.com/vig-os/tessera/issues/1139)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S7**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1135 (ADR-0071 step S3); #1137 (ADR-0071 step S5), #1138 (ADR-0071 step S6)
- **Acceptance proof:** Completion/cancellation/orphan cleanup and creation-crash tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
