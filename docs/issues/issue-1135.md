---
type: issue
state: open
created: 2026-12-07T00:04:54Z
updated: 2026-12-07T00:09:18Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1135
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:49.412Z
---

# [Issue 1135]: [ADR-0071 step S3: Local-root selection, lock order and cross-process quota reservations](https://github.com/vig-os/tessera/issues/1135)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S3**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1134 (ADR-0071 step S2)
- **Acceptance proof:** Local-root selection, lock order and cross-process quota reservations. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
