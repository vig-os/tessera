---
type: issue
state: open
created: 2026-12-01T17:09:31Z
updated: 2026-12-01T17:09:31Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1074
comments: 0
labels: feature, area:ci, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:17.292Z
---

# [Issue 1074]: [ADR-0068 step 5d: encoder feature-isolation gate](https://github.com/vig-os/tessera/issues/1074)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **5d**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1072 (step 5b), #1073 (step 5c).
- **Acceptance proof:** Paired encoder closures are equal with and without `ome-zarr`; a `zarrs/gzip` negative control fails the gate. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
