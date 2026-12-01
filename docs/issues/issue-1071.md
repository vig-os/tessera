---
type: issue
state: open
created: 2026-12-01T17:09:26Z
updated: 2026-12-01T17:09:26Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1071
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:18.944Z
---

# [Issue 1071]: [ADR-0068 step 5a: bytes/endian/transpose codec adapter for OME-Zarr input](https://github.com/vig-os/tessera/issues/1071)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **5a**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1070 (step 4b).
- **Acceptance proof:** Source bits, bounds, fill values and edge chunks are exact. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
