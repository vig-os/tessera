---
type: issue
state: open
created: 2026-12-01T17:09:20Z
updated: 2026-12-01T17:09:20Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1068
comments: 0
labels: feature, area:core, area:imaging
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:20.498Z
---

# [Issue 1068]: [ADR-0068 step 3: built-in `wsi` product schema](https://github.com/vig-os/tessera/issues/1068)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **3**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1066 (step 1), #1067 (step 2).
- **Acceptance proof:** Blocks, sample formats, metadata tiers, the source edge and recipe constraints are enforced. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
