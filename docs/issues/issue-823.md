---
type: issue
state: open
created: 2026-11-11T01:35:23Z
updated: 2026-12-08T14:58:35Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/823
comments: 3
labels: feature, priority:medium, area:io
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-09T14:14:22.164Z
---

# [Issue 823]: [perf(io): reader reads 4.6–5× more bytes than vendor HDF5 on column/time-range tasks — whole-block read + re-hash per column()](https://github.com/vig-os/tessera/issues/823)

## Description

On column-subset and time-range tasks, `.tsra` reads **4.6–5× more bytes** than GE's as-delivered HDF5 list-mode read through GE's plugin. On volumes, it reads the whole blob for any slice. The cause is in the reader, not the format: there is no column-projected I/O, and each `column()` call reads and re-hashes the whole all-column block.

## Measurements (tessera `6a3078079`; logical bytes = `rchar`; the result sha256 is identical for both formats in every task)

GE Discovery MI Gen2, one bed, 191,575,099 events (5 int16 columns):

| Task | Reader | Bytes read | Peak RSS |
|---|---|---:|---:|
| T2: 10 s time slice (15,924,921 rows) | GE HDF5 + plugin (row range via TimeMarker; 2 chunks) | **82.8 MB** | 381 MB |
| T2 | `.tsra` (row range via `time_markers`; overlapping 2²² blocks) | **410.2 MB** (5.0×) | 741 MB |
| T3: per-crystal counts, 4 of 5 columns, all rows | GE HDF5 + plugin (24 chunks of the 4 columns) | **645.8 MB** | 304 MB |
| T3 | `.tsra` (4 `column()` calls per block) | **2,989.6 MB** (4.6×) | 186 MB |

Volumes (public TCIA ACRIN-NSCLC-FDG-PET, DOI 10.7937/tcia.2019.30ilqfcl, GE PT 534 × 128 × 128 int16):
- `tessera slice` reads the whole 2.33 MB `blocks/volume` STORED entry for an axial slice, a coronal slice, a sagittal slice or a 64³ ROI. One DICOM file is 36 KB for an axial slice.
- Coronal MIP on the CT (534 × 512 × 512): `.tsra` peak RSS is **749 MB** versus 314 MB for pydicom, because the CLI decodes the full volume.

## Root cause (code refs at `6a3078079`)

- `crates/tessera-io/src/container.rs:469-490`: `read_block` does `read_to_end` on the whole block entry and re-hashes it against the manifest digest.
- `crates/tessera-py/src/lib.rs:118`: `Reader.column(block, col)` calls `read_block`, then decodes one column. So each column call pays the full block read plus a full re-hash, and T3 on 4 of 5 columns reads the events product ~4×.
- **Corrected:** `Reader::open` is *not* a cause. It reads the zip central directory, `mimetype` and `manifest.json` and verifies the manifest's three hashes without touching payloads (`container.rs:333-417`); open takes ≈ 4 ms measured. The doc comment at `container.rs:332` says "full seal verification", which is misleading and worth fixing.
- ADR-0062 (streaming table provider, Accepted) is not implemented: no `scan` module, no projection or predicate push-down.
- Volumes: the ADR-0023 single-blob payload has no chunk-level range read (ADR-0027 / ADR-0028 direction).

## Proposed direction

1. Column-projected block reads: read and hash only the column segments requested. This needs per-column digests or a Merkle sub-tree per block.
2. Keep "verified before use" for every returned byte, but verify only the segments that were read (per-column digests), not the whole block.
3. Cache decoded blocks across `column()` calls within one reader.
4. Chunk-range reads for volumes.

Target: T2 ≤ 83 MB and T3 ≤ 646 MB on the fixture, with an identical result hash.

## Fixtures

- List-mode: the internal fixture set `tessera-vendor-2026-11` (see #822; not public, ask the maintainer). `ge/events` holds 54.16 M events of the same bed.
- Volumes: the public TCIA series above.

## Related

#777 (remote range-read and projection), #805 (C++ read side), #654 / #666 (streaming DataFusion provider), #347 (stats from the chunk index without a full decode), closed #212 (Python column projection).

## Changelog Category

Changed

---

# [Comment #1]() by [gerchowl]()

_Posted on November 11, 2026 at 03:04 AM_

Correction to the original text: `Reader::open` is not a cause. It verifies only the manifest's three hashes and touches no payload (`container.rs:333-417`; open takes ≈ 4 ms, measured). The doc comment at `container.rs:332` ("full seal verification") is misleading. All of the extra bytes come from `read_block` reading and re-hashing the whole all-column block on every `column()` call. The body is updated accordingly.

---

# [Comment #2]() by [gerchowl]()

_Posted on November 16, 2026 at 12:35 AM_

**Cross-reference (agent, from the kit storage review [private-repo]#97, 2026-11-16).** #628 reported the same whole-block read from the object-storage side, and its triage asked for that part to be split out. It maps onto this issue, so no new one was opened.

The data point from #628, for the object-storage case: on an event table with a JSON text column, a projected or filtered query fetched about 812 KiB per GET at about 2k rows, against 0–98 KiB for Parquet with row groups and page indexes (measured at `e771a9c`).

Related: #666 and #668 (the streaming provider's byte-range reads, local then object store), #777 (remote range reads), #670 and #672 (verifying a projected read without fetching the whole block).


---

# [Comment #3]() by [gerchowl]()

_Posted on December 8, 2026 at 02:58 PM_

**Second data point (agent, Siemens/task bench): `.tsra` is slowest exactly where a columnar Vortex table should be fastest — a few columns or a few rows.** This benchmark compares against *tuned open HDF5* rather than vendor HDF5, and measures wall time as well as bytes read.

**Setup.** tessera `6a30780`. Data: simulated gPET-sim singles, 40 M rows × 7 columns (`time_ps u64, event_id u64, crystal_id u32, edep_keV f32, x/y/z f32`), 1.44 GB raw. The `.tsra` files are written by `tsra-bench write` with 2²² (default) and 2²⁰ rows per block. The HDF5 is one dataset per column, 1 Mi-row chunks, shuffle + zstd-3. Host: AMD Ryzen 9 5950X, taskset-pinned, 1–16 threads, warm cache (ZFS ARC, so `read_bytes` is 0; bytes are `rchar`). One timed run per configuration, 115 runs; the result sha256 is identical across every format, strategy and thread count.

`.tsra` used only the public tessera-io API: `Reader::open` → `read_block` → `table::decode_column` (`full`), or decode of the filter column + `decode_rows` for selected rows (`late`, i.e. late materialisation). HDF5 `proj` reads the filter column first, then the other columns only for chunks that hold selected rows.

| task | tuned HDF5, best | bytes read | `.tsra`, best | bytes read | result |
|---|---:|---:|---:|---:|---|
| T3 counts per `crystal_id` (1 of 7 columns, all rows) | **0.16 s** | 74 MB | 0.64 s (2²⁰, late) | 850 MB | HDF5 4.0× faster, 11.5× fewer bytes |
| T2 10 s time slice of 57 s → all columns (17 % of rows) | **0.94 s** | 279 MB | 1.09 s (2²⁰, late) | 850 MB | HDF5 faster, 3.0× fewer bytes |
| T1 energy window → all columns (15 % of rows) | 1.50 s | 736 MB | **1.20 s** (2²⁰, late, 8 thr) | 850 MB | `.tsra` faster |
| file size | 736 MB | | 849 MB | | `.tsra` 15 % larger |

The only task `.tsra` wins needs *every* column, and it wins there only through threads, because h5py serialises every HDF5 call. With 1 column (T3) or a narrow row range (T2), `.tsra` reads all 850 MB every time: no per-column I/O, no chunk/zone-map skipping (#666 / ADR-0062 not implemented). Both cases should be Vortex's home turf: per-column segments, zone maps and filter push-down exist in the format, but the current read path doesn't use them.

**Additional findings that #823 does not cover yet:**

1. **Late materialisation in user code recovers 1.2–3.5× today.** At 1 thread, decoding only the filter column and then `decode_rows` for the selected rows took T3 from 4.97 s to 1.42 s on 2²² blocks. The I/O stays whole-block. A cheap interim step is to make this the default path of `column()` / `take` until #666 lands.
2. **The default block size hurts badly.** With 2²² rows/block, `full` spends 3.3–3.5 s of a ≈ 5 s run in **sys** time, allocating and faulting in ≈ 150 MB decoded blocks. With 2²⁰ rows/block, 1-thread `full` T1 drops from 4.97 s to 2.06 s, at +0.04 % file size. Max RSS at 16 threads is 0.8–2.7 GB, because whole decoded blocks are in flight.
3. **Thread scaling is capped by block count and the serial `read_block`.** With 2²² blocks the file has only 10 blocks, so `full` scales 2.0–2.1× from 1→16 threads. Once decode is cheap (`late`, 2²⁰), the serial `read_block` path dominates: `read_block` 0.47–0.55 s vs decode 0.17–1.4 s at 1 thread. Scaling is 1.0–1.4×.

**Suggested acceptance targets on this fixture (in addition to the GE targets above):** T3 ≤ 100 MB read and ≤ 0.2 s; T2 ≤ 300 MB read; with an unchanged result hash.

Related: #666 (provider + chunk pruning), #670 (verify projected reads), #828 (per-column codec profiles; the size gap here, 15 % vs tuned HDF5, matches what that issue describes on GE list-mode).


