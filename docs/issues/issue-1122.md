---
type: issue
state: open
created: 2026-12-07T00:04:07Z
updated: 2026-12-07T00:08:55Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1122
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:56.425Z
---

# [Issue 1122]: [ADR-0070 step P6: Fresh-inode recovery, torn tails, segment rotation and EIO/crash seams](https://github.com/vig-os/tessera/issues/1122)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P6**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1120 (ADR-0070 step P4), #1121 (ADR-0070 step P5)
- **Acceptance proof:** Fresh-inode recovery, torn tails, segment rotation and EIO/crash seams. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
