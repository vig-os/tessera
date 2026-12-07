---
type: issue
state: open
created: 2026-12-07T00:03:07Z
updated: 2026-12-07T00:08:24Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1105
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:05.790Z
---

# [Issue 1105]: [ADR-0069 step 8: Base anti-join, projection/limit behavior, overwritten/deleted regression](https://github.com/vig-os/tessera/issues/1105)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **8**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1104 (ADR-0069 step 7)
- **Acceptance proof:** Base anti-join, projection/limit behavior, overwritten/deleted regression. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
