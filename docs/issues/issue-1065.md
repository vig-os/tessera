---
type: issue
state: open
created: 2026-12-01T17:09:13Z
updated: 2026-12-01T17:09:13Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1065
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:22.001Z
---

# [Issue 1065]: [ADR-0068 step 0c: lane-local digest controls](https://github.com/vig-os/tessera/issues/1065)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **0c**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1064 (step 0b).
- **Acceptance proof:** On a synthetic OME lane, a serde_json bump moves only that lane's digest (Arrow/Parquet pre-images and seals stay byte-equal); a missing classification fails the gate. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
