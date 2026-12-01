---
type: issue
state: open
created: 2026-12-01T17:09:50Z
updated: 2026-12-01T17:09:50Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1083
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:11.796Z
---

# [Issue 1083]: [ADR-0068 step 12: CLI `ingest array --from ome-zarr` with `--product` and source/spec inputs](https://github.com/vig-os/tessera/issues/1083)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **12**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1069 (step 4a), #1080 (step 9), #1082 (step 11).
- **Acceptance proof:** The new flags work end to end on a bioformats2raw store. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
