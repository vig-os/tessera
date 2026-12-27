---
type: issue
state: open
created: 2026-12-26T09:09:36Z
updated: 2026-12-26T09:09:36Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1220
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-27T08:10:27.352Z
---

# [Issue 1220]: [io(table): streamed table seal (push_table/OpenTable) emits no .cidx, so block pruning reads and hashes every block](https://github.com/vig-os/tessera/issues/1220)

**Found by:** petsys-rs evaluating sealed hits tables (exo-pet/petsys-rs#60), on real PETsys data at v0.1.0-alpha.9.

**Evidence:**
- Only the in-memory `table_job_indexed` writes a column-index sidecar (`stream.rs:226-237`). `push_table` and `OpenTable` have no index option.
- Without a sidecar, `block_stats` falls back to `read_block` + digest + `decode_column` (`multiblock.rs:325-327`).

**Impact:** a 30-min run gives about 1.16e9 hits, a 7.2 GB table in 277 blocks of 4.19 M rows. A 1 % time window on `frame_id` reads and blake3-hashes all 7.2 GB, where the stats would prune to about 3 blocks.

**Proposal:** add a stat column to `push_table`/`OpenTable` (e.g. `frame_id`), folded live as in `TableMultiBlockSink::with_live_index`. Emit one `.cidx` per leaf, byte-identical to what the batch path writes, and test that equality.
