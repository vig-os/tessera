---
type: issue
state: open
created: 2026-12-01T17:09:41Z
updated: 2026-12-01T17:09:41Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1079
comments: 0
labels: feature, area:io, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:14.496Z
---

# [Issue 1079]: [ADR-0068 step 8: bounded staging from OME-Zarr chunks to the encoder](https://github.com/vig-os/tessera/issues/1079)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **8**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1074 (step 5d).
- **Acceptance proof:** Fixed output chunks, exact u8 samples, atomic publication. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
