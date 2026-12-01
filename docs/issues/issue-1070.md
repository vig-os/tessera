---
type: issue
state: open
created: 2026-12-01T17:09:23Z
updated: 2026-12-01T17:09:23Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1070
comments: 0
labels: feature, area:imaging, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:19.493Z
---

# [Issue 1070]: [ADR-0068 step 4b: NGFF group and axis parser](https://github.com/vig-os/tessera/issues/1070)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **4b**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1069 (step 4a).
- **Acceptance proof:** Zarr v3 / NGFF 0.5 selection, singleton squeeze and channel permutation. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
