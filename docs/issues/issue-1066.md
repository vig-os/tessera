---
type: issue
state: open
created: 2026-12-01T17:09:15Z
updated: 2026-12-01T17:24:48Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1066
comments: 0
labels: feature, area:core, area:imaging
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:21.551Z
---

# [Issue 1066]: [ADR-0068 step 1: planar spatial binding for interleaved-channel arrays](https://github.com/vig-os/tessera/issues/1066)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **1**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** none.
- **Acceptance proof:** World coordinates are channel-independent; bad bindings are refused. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
