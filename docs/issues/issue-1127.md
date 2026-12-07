---
type: issue
state: open
created: 2026-12-07T00:04:25Z
updated: 2026-12-07T00:09:03Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1127
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:53.780Z
---

# [Issue 1127]: [ADR-0070 step P11: Drain intent, guarded gc, checkpoint-based journal trim and tests](https://github.com/vig-os/tessera/issues/1127)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P11**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1123 (ADR-0070 step P7); #1126 (ADR-0070 step P10)
- **Acceptance proof:** Drain intent, guarded gc, checkpoint-based journal trim and tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
