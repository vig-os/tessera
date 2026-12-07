---
type: issue
state: open
created: 2026-12-07T00:03:18Z
updated: 2026-12-07T00:08:29Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1108
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:04.185Z
---

# [Issue 1108]: [ADR-0069 step 11: Default-budget/spill integration for resolver, retained buffers and joins](https://github.com/vig-os/tessera/issues/1108)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **11**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1107 (ADR-0069 step 10); #1140 (ADR-0071 step S8); #1145 (ADR-0071 step S13)
- **Acceptance proof:** Default-budget/spill integration for resolver, retained buffers and joins. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
