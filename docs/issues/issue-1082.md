---
type: issue
state: open
created: 2026-12-01T17:09:48Z
updated: 2026-12-01T17:09:48Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1082
comments: 0
labels: feature, area:ci
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:12.435Z
---

# [Issue 1082]: [ADR-0068 step 11: OME-Zarr corpus and CI integration](https://github.com/vig-os/tessera/issues/1082)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **11**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1077 (step 6c), #1080 (step 9), #1081 (step 10).
- **Acceptance proof:** Cross-arch, feature-set and worker-count hashes agree; negative controls fail. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
