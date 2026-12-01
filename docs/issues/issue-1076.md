---
type: issue
state: open
created: 2026-12-01T17:09:35Z
updated: 2026-12-01T17:09:35Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1076
comments: 0
labels: feature, area:ci, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:16.164Z
---

# [Issue 1076]: [ADR-0068 step 6b: concrete lane and backend gates](https://github.com/vig-os/tessera/issues/1076)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **6b**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1075 (step 6a).
- **Acceptance proof:** Exhaustive dispatch coverage; generated bump controls for every registered decoder (zstd, zstd-safe, zstd-sys, blusc, zrip, lz4_flex, flate2, zlib-rs, serde_json); conflicting backend checks fail. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
