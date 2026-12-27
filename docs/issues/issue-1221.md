---
type: issue
state: open
created: 2026-12-26T09:09:37Z
updated: 2026-12-26T09:09:37Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1221
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-27T08:10:26.947Z
---

# [Issue 1221]: [table: tessera-table-v2 admits integer Delta for sorted ints (profile bump)](https://github.com/vig-os/tessera/issues/1221)

**Found by:** petsys-rs evaluating sealed hits tables (exo-pet/petsys-rs#60).

**Evidence:**
- `DeltaScheme` is excluded from the table profile (`table.rs:1143-1148`).
- A sorted `frame_id` (1.47 M hits, 183 k frames) costs 0.31 B/hit with run-end + offset bit-packing. The delta entropy is 0.09 B/hit, and Parquet DELTA_BINARY_PACKED gives 0.175.

**Impact:** 0.15–0.2 B/hit, about 3 % of the hits table, or 160–250 MB per 30-min run.

**Proposal:** admit `DeltaScheme` under a profile bump (tessera-table-v2), with cross-arch determinism evidence that it gives byte-identical output on x86-64 and aarch64.
