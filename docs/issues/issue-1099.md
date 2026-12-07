---
type: issue
state: closed
created: 2026-12-07T00:02:45Z
updated: 2026-12-07T09:55:11Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1099
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:08.974Z
---

# [Issue 1099]: [ADR-0069 step 2: Shared snapshot lease, descriptor lifetime, crash and multi-process tests](https://github.com/vig-os/tessera/issues/1099)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **2**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1098 (ADR-0069 step 1)
- **Acceptance proof:** Shared snapshot lease, descriptor lifetime, crash and multi-process tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
