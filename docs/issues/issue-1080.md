---
type: issue
state: open
created: 2026-12-01T17:09:43Z
updated: 2026-12-01T17:09:43Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1080
comments: 0
labels: feature, area:imaging, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:13.956Z
---

# [Issue 1080]: [ADR-0068 step 9: multi-level pyramid ingest orchestration](https://github.com/vig-os/tessera/issues/1080)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **9**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1067 (step 2), #1068 (step 3), #1078 (step 7), #1079 (step 8).
- **Acceptance proof:** N source levels become N arrays; no rebuild from level 0 and no sibling products. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
