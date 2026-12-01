---
type: issue
state: open
created: 2026-12-01T17:09:21Z
updated: 2026-12-01T17:09:21Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1069
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:19.999Z
---

# [Issue 1069]: [ADR-0068 step 4a: ome-zarr feature graph and CLI feature forwarding](https://github.com/vig-os/tessera/issues/1069)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **4a**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 250 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #454, #1065 (step 0c).
- **Acceptance proof:** The future `full` CLI feature is introduced or extended; a feature-off build returns a clear error. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
