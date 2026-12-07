---
type: issue
state: open
created: 2026-12-07T00:04:32Z
updated: 2026-12-07T00:09:07Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1129
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:52.719Z
---

# [Issue 1129]: [ADR-0070 step P13: Clean frozen descriptor, writer invalidation and read-only tests](https://github.com/vig-os/tessera/issues/1129)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P13**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1123 (ADR-0070 step P7); #1128 (ADR-0070 step P12)
- **Acceptance proof:** Clean frozen descriptor, writer invalidation and read-only tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
