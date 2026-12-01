---
type: issue
state: open
created: 2026-12-01T17:09:37Z
updated: 2026-12-01T17:09:37Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1077
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:15.599Z
---

# [Issue 1077]: [ADR-0068 step 6c: per-lane decoder recipe emission](https://github.com/vig-os/tessera/issues/1077)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **6c**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1076 (step 6b).
- **Acceptance proof:** `PREIMAGE_VERSION` (decode_path.rs:71, used by `lane_preimage_in`) becomes a per-lane value: OME-Zarr emits `v3;pins=...;backends=...`, existing lanes keep `v2;`. The serde_json isolation check is repeated against the real OME lane. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
