# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0-alpha.10](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.9...tessera-io-v0.1.0-alpha.10) - 2026-12-08

### Added

- *(io)* fence GC behind nonblocking exclusive leases
- *(io)* retain shared snapshot GC leases
- *(io)* scaffold durable GC lease layout 3

### Other

- *(io)* scan-local Vortex session setup (#666 step 8) ([#1197](https://github.com/vig-os/tessera/pull/1197))
- *(io)* own scan-local Vortex sessions

### Added

- Metadata-only scan planning with validated window budgets and capped, ordered partitions (#1165).
- Shared read-only GC leases retain snapshot objects across tasks and processes; GC refuses busy readers.

### Changed

- Factor Vortex read session ownership for scan-local runtimes with caller-selected workers; existing
  reads keep their worker defaults, encodings, editions and decoded bytes.

- **Breaking:** repository layout 3 requires a stable GC lock. Earlier layouts are refused; export with the old
  build, then import into a new repository. No in-place migration is provided.

## [0.1.0-alpha.9](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.8...tessera-io-v0.1.0-alpha.9) - 2026-12-06

### Added

- *(core)* planar spatial binding for interleaved-channel arrays

### Fixed

- typed errors for unstored lineage targets and missing fork tokens

## [0.1.0-alpha.8](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.7...tessera-io-v0.1.0-alpha.8) - 2026-11-27

### Added

- *(cli)* collection commit/log/diff and pin commands
- *(io)* pins (ADR-0067 step 6) ([#1033](https://github.com/vig-os/tessera/pull/1033))
- *(io)* commit_collection, log and history (ADR-0067 step 5) ([#1028](https://github.com/vig-os/tessera/pull/1028))
- *(io)* commit_collection, log and history (ADR-0067 step 5)
- *(io)* collections in the repository; gc marks through members (ADR-0067 step 4) ([#1022](https://github.com/vig-os/tessera/pull/1022))
- *(io)* store collections and mark through members
- *(io)* [**breaking**] repository layout 2 with typed, namespaced refs

### Fixed

- *(io)* a crashed init can be retried; init never writes into a refused directory ([#1037](https://github.com/vig-os/tessera/pull/1037))
- honour TESSERA_MAX_THREADS everywhere; the wall-clock perf ratchet is opt-in ([#1031](https://github.com/vig-os/tessera/pull/1031))
- *(io)* preserve lineage kinds and bound gc history paths
- *(io)* table leaves must agree on unit, scale and referencing ([#1014](https://github.com/vig-os/tessera/pull/1014))
- *(io)* enforce interpreting metadata in table leaf contracts
- *(io)* fence repository initialization entry checks
- *(io)* lineage names map to ref files injectively

### Other

- encoded member names everywhere; wording; Python mismatch fallback
- *(io)* require the middle collection in gc error paths
- *(io)* tighten metadata mismatch diagnostics and streaming coverage
- *(corpus)* a whole-archive golden with a derived block; exhaustive #916 table ([#1013](https://github.com/vig-os/tessera/pull/1013))
- *(corpus)* add derived archive golden and exhaustive cross-check

### Added

- Atomic `Repository::commit_collection` validates CAS, lineage kind and identity, supersedes pins and
  recursive member closure before storage; new products, payloads and sub-collections can be supplied in
  the same fenced call. Collection commits use the existing log cache. `Repository::history` returns
  distinct sealed versions in depth-first preorder, supersedes before forked_from, and reports unreadable
  predecessors with typed errors and bounded provenance paths (ADR-0067 step 5, #1000).

## [0.1.0-alpha.7](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.6...tessera-io-v0.1.0-alpha.7) - 2026-11-25

### Added

- [**breaking**] derived blocks leave content_hash (ADR-0028 §4)
- [**breaking**] seal the stored canonical bytes (ADR-0066 A′ cutover)
- *(core)* stored-bytes seal groundwork (ADR-0066 A′, part 1 of 2)
- *(io)* writers emit the JCS form of every sealed JSON document

### Fixed

- *(io)* [**breaking**] a fenced single writer per repository (ADR-0036 §2)
- *(py)* nullable table columns read as masked arrays
- refuse a chunk index without its block, in every reader and writer
- *(cli)* never copy a chunk index; trust only derived ones
- *(cli)* rebuild a copied block's index instead of copying it
- *(cli)* copied blocks land primary; removal cascades to derived blocks
- *(corpus)* refuse a repeated or compressed member in the reference reader
- *(core)* name a lost seal member exactly and make write_pair crash-consistent

### Other

- *(io)* move the durable file-system steps into a shared module

## [0.1.0-alpha.6](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.5...tessera-io-v0.1.0-alpha.6) - 2026-11-19

### Added

- *(io)* [**breaking**] record the codec profile in every sealed table spec
- *(io)* sequenced table input on StreamWriter, seq-ordered from any thread
- *(io)* [**breaking**] record the vortex edition in every sealed table spec
- *(io)* stream a partitioned table whose row count is known only at close

### Fixed

- *(core)* refuse NaN, infinity and loosely spelt numbers at every entry point
- *(cli)* report a parent refused for an inexact integer as corrupt
- *(core)* seal only integers a double holds exactly (I-JSON)
- *(io)* a sequenced table's refusal poisons its writer, so finish seals nothing
- *(io)* refuse a block name listed twice in the repository's commit
- *(core,io)* refuse a block name listed twice in one product
- *(core)* verify a manifest's seal over the object it parsed
- *(io,py,deps)* read a .tsra the one way every zip reader does (GHSA-m665-v7pm-7grj) ([#862](https://github.com/vig-os/tessera/pull/862))
- *(io)* hold every .tsra record to the bytes the writer emits
- *(io)* verify every byte of a .tsra, not only its entries
- *(io)* serve a local header's small cloud reads from one GET
- *(io,py,deps)* read a .tsra the one way every zip reader does (GHSA-m665-v7pm-7grj)
- *(ci)* put the cargo test checks' TMPDIR on a RAM fs

### Other

- *(io)* every leaf of a sequenced table carries the writer's edition
- *(io)* make the #472 guard's messages match what it asserts
- *(nix)* fail the #468 and #472 guards unless exactly one test ran
- *(adr)* state the table forward-read limit of the vortex 0.93 event
- *(corpus)* regenerate the table goldens for the vortex 0.93 format event
- *(deps)* [**breaking**] move vortex from the 0.75 fork to 0.93.0 on a rebased fork pin
- mark logical tables done in the feature matrix

## [0.1.0-alpha.5](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.4...tessera-io-v0.1.0-alpha.5) - 2026-11-11

### Added

- *(io)* [**breaking**] deprecate table_job_streaming, refusing tables above BLOCK_ROWS
- *(io)* hold push_table's workers before they read, and test the W + 1 bound
- *(io)* add StreamWriter::push_table, a disk-staged streaming partition
- *(io)* [**breaking**] write multi-block tables as marked <table>/NNNN leaves
- *(io)* name LogicalTableView's table name `name`, deprecate `prefix`
- *(io)* run the shared partition check in unpack and pack_dir
- *(io)* resolve table names through table_group in every reader
- *(core)* add the ADR-0064 partition marker to TableSpec ([#728](https://github.com/vig-os/tessera/pull/728))
- *(core)* add the ADR-0064 partition marker to TableSpec

### Fixed

- *(io)* hold each committed block as its journal line, not a BlockRef
- *(io)* make every directory entry a journal line names durable before it
- *(io)* make WriteSession::recover crash-safe and idempotent
- *(core,io,ingest,cli)* [**breaking**] validate block names into one type and join them by plain components only

### Other

- *(adr)* amend ADR-0064 §8/§8.1 with c_leaf · n and a tmpfs parallelism run
- *(io)* check push_table's per-block heap model and document its bound
- *(io)* commit a legacy events_NNNN fixture with a pinned content_hash
- *(io)* prove .cidx pruning over a partitioned table reads no leaf
- *(io)* fail the S3 tests when the s3-range-read check loses its endpoint
- *(io)* run the S3 range-read check against versitygw, sandbox-independent

## [0.1.0-alpha.4](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.3...tessera-io-v0.1.0-alpha.4) - 2026-10-29

### Fixed

- *(io)* poison a write session on a failed journal write and commit staged blocks by a verified rename
- *(io)* [**breaking**] stream one canonical table block to a staged file and commit it by a hashing streamed append
- *(io)* bound every StreamWriter job with a credit window released on in-order commit
- *(io)* keep values under a NULL out of the chunk-index digest
- *(io)* honour Column::nullable in encode_streaming
- *(io)* decode the dtype default under a NULL, not the codec fill

## [0.1.0-alpha.2](https://github.com/vig-os/tessera/compare/tessera-io-v0.1.0-alpha.1...tessera-io-v0.1.0-alpha.2) - 2026-10-19

### Added

- *(cli)* serve array stats from the chunk-index with no decode, and add stats --json
- *(ingest)* generic array ingest — NumPy .npy and .npz (ADR-0056 P1)
- *(cli,core)* tessera provenance walk and inspect --resolve-config ([#490](https://github.com/vig-os/tessera/pull/490))

### Fixed

- *(io)* chunk statistics on nullable columns with nulls
- *(deps)* upgrade rustls and zip past RUSTSEC-2026-0346..0349/0367..0369
- *(cli,io)* pin inspect --json, guard stage-dir downgrade resume, route verify through the resource cap, 5.5x single-column reads ([#479](https://github.com/vig-os/tessera/pull/479))
- *(io)* gate seal determinism across build profiles and pin the #468 vortex limitation ([#474](https://github.com/vig-os/tessera/pull/474))
- *(io)* close the encode-trace callsite race under CPU contention ([#465](https://github.com/vig-os/tessera/pull/465))
- *(ingest)* seal the ADR-0058 recipe on the streaming path and surface it in inspect ([#453](https://github.com/vig-os/tessera/pull/453))

### Other

- *(deps)* pin vortex to a patched fork for #468/#472 ([#481](https://github.com/vig-os/tessera/pull/481))

## [0.1.0-alpha.1](https://github.com/vig-os/tessera/releases/tag/tessera-io-v0.1.0-alpha.1) - 2026-09-23

### Added

- *(io)* close the array dtype envelope — i1/u1/b1/f2 via checked transparent widening ([#418](https://github.com/vig-os/tessera/pull/418)) ([#420](https://github.com/vig-os/tessera/pull/420))
- *(io)* nullable table columns — a validity mask, not a sentinel ([#360](https://github.com/vig-os/tessera/pull/360))
- *(table)* Bool + Utf8 ColumnData — first-class boolean & string columns ([#354](https://github.com/vig-os/tessera/pull/354))
- *(cli)* --verify deep opt-in on tree/inspect; honest seal-vs-verified badge (#268 part 1) ([#341](https://github.com/vig-os/tessera/pull/341))
- *(core)* table Column carries unit/description/short_name/scale ([#307](https://github.com/vig-os/tessera/pull/307)) ([#312](https://github.com/vig-os/tessera/pull/312))
- *(core)* table Column carries unit/description/short_name/scale ([#307](https://github.com/vig-os/tessera/pull/307))
- *(format)* self-contained .tsra — embed signature + ingest provenance as non-sealed aux/ members ([#259](https://github.com/vig-os/tessera/pull/259))
- *(blob)* cloud-aware extract + verify-while-pack + opt-in parallel blake3 ([#234](https://github.com/vig-os/tessera/pull/234))
- *(blob)* bounded-memory streaming ingest + extract (closes #231) ([#232](https://github.com/vig-os/tessera/pull/232))
- opaque blob/"junk" block — bit-faithful preservation of un-parsed vendor raw ([#229](https://github.com/vig-os/tessera/pull/229)) ([#230](https://github.com/vig-os/tessera/pull/230))
- *(signing)* bind signed_at + key_format; ssh-ed25519 loader; usage tests-as-docs
- *(io,cli)* tessera push / pull — in-Rust OCI registry client
- *(io,cli)* forget + gc — reclaim space from deleted lineages (ADR-0036)
- *(io)* content-addressed repository — CoW versioning object store (ADR-0036)
- *(io,cli)* #225 cloud-read landing — public open_url + tail-prefetch + cohort prune-before-fetch (goal pt3)
- *(io,py)* cross-block read/query over multi-block tables — LogicalTableView (goal pt1)
- *(io,cli)* adaptive thread allocator — WriteConfig::balanced + tessera bench write --auto
- *(io,ingest)* multi-block listmode ingest — parallel encode + constant-memory >RAM (ADR-0026/0034 §3)
- *(io,cli)* WriteConfig (SSoT workers+ram_budget) + tessera bench write — size your system, ADR-0034-honest
- *(core,io)* #223 / ADR-0033 — content-addressed collection model + 3 projections
- *(io)* #225 spike — range-read a .tsra from object storage (MinIO/S3), prune-before-fetch
- *(io)* durable atomic header write — close metadata-first row gaps, flip ◑→✓
- *(io)* local-filesystem WORM enforcement (write_retention + worm_remove/overwrite)
- *(io)* encode-path tracing — raw→encoded→ratio→codec on every block (observability #26)
- *(io)* OCI artifact manifest for .tsra distribution ([#209](https://github.com/vig-os/tessera/pull/209))
- *(io)* WORM retention mechanism (compliance/governance hold + mutation guard)
- *(io)* sign/verify a .tsra container via a .sig.json sidecar (S16 end-to-end)
- *(io)* structured write-path tracing (SSoT observability on every committed block)
- ADR-0030 §5 — deformable-warp apply (deformation-field point resolve)
- *(io)* ADR-0028 §5 — wire the fused fold into TableStreamWriter (live index)
- *(io)* ADR-0028 §5 — wire fused sidecar emission into the StreamWriter committer
- *(io)* ADR-0028 §5 — table_block_with_index fused emit (table counterpart)
- *(io)* ADR-0028 §5 — array_block_with_index fused emit primitive
- *(io)* ADR-0028 — array MIP projection (the fold-one-axis case)
- *(io)* array_pyramid — full array multiscale pyramid (ADR-0028 §7)
- *(io)* downsample_max_3d — array multiscale pyramid level (ADR-0028 §7)
- *(io)* array::to_coo — concrete COO sparse encoding (ADR-0031 §2)
- *(io)* derived-sidecar tag on the chunk-index block (ADR-0028 §4)
- emit chunk-index as an additive companion manifest block (ADR-0028 §3)
- *(io)* array_chunk_index — n-D chunk-grid {hash,stats} index (ADR-0028 §3)
- *(io)* ArrayData::as_i64 — integer accessor for array chunk-stats (ADR-0028 §3)
- *(io)* wire chunk-index into the table encoder (ADR-0028 §3)
- *(io)* streaming table accumulator + matrix sync to v0.2 (#203, ADR-0026)
- *(io)* encode_streaming — lazy bounded-RAM table encode == batch (#203, ADR-0026)
- *(io)* always-chunked table encoder (fixed 2^16 row-groups) (#203, ADR-0026)
- *(io)* StreamWriter — bounded-memory parallel-encode streaming engine ([#203](https://github.com/vig-os/tessera/pull/203))
- *(io)* pluggable array codecs — pcodec (default) · zstd · auto ([#213](https://github.com/vig-os/tessera/pull/213))
- *(io,py)* table column projection — read one column, not the whole block ([#212](https://github.com/vig-os/tessera/pull/212))
- *(py)* write path — Builder packs .tsra from numpy ([#210](https://github.com/vig-os/tessera/pull/210))
- *(py)* decode array/table blocks to numpy ([#210](https://github.com/vig-os/tessera/pull/210))
- *(io)* perf-SLA Rust benches + machine-independent ratio gate (P4, #206)
- *(io)* range-read validation — CountingReader proves .tsra cloud-readability (P2/S6, #196)
- *(io)* streaming write engine — WriteSession fragment-append + crash-recovery (P3/S17, #203)
- *(io)* real Vortex table payloads in conformance; ALP-exclusion determinism (P3, #203)
- *(io)* real table backend — Vortex columnar encode/decode (P3, #203)
- *(io)* real array payloads in conformance corpus; pcodec default (P3, #203)
- *(io)* real array backend — zarrs+pcodec encode/decode (P3, #203)
- *(io)* P4 — conformance corpus + SPEC.md; deterministic .tsra ([#204](https://github.com/vig-os/tessera/pull/204))
- *(cli)* tessera CLI — pack/unpack/verify/inspect ([#205](https://github.com/vig-os/tessera/pull/205))
- *(io)* P2 — .tsra container reader/writer, read-path-first ([#202](https://github.com/vig-os/tessera/pull/202))

### Fixed

- *(table)* register Vortex Pco for float columns — f64 tables were stored raw ([#380](https://github.com/vig-os/tessera/pull/380)) ([#384](https://github.com/vig-os/tessera/pull/384))
- *(io)* let b1/str columns through the streaming write path ([#359](https://github.com/vig-os/tessera/pull/359))
- *(signing)* sign the envelope + carry the sidecar through push/pull; ADR-0037
- *(io)* downsample derives the level world_frame (ADR-0028 §7 ∘ ADR-0030 §3)
- *(io)* to_coo honours explicit fill_value (ADR-0031 §4 — audit finding)

### Other

- *(table)* grid-parallel numeric decode — uncap the column-count fan-out ([#352](https://github.com/vig-os/tessera/pull/352)) ([#385](https://github.com/vig-os/tessera/pull/385))
- *(verify)* fan the L2 payload probe across the worker pool ([#371](https://github.com/vig-os/tessera/pull/371))
- *(integrity)* pin everyday tamper/trust cases + the L1/L2 verify ladder ([#369](https://github.com/vig-os/tessera/pull/369))
- *(io)* random take reads only the selected rows (Vortex row-index pushdown) ([#361](https://github.com/vig-os/tessera/pull/361))
- *(table)* make reads fast — projection, pooled runtime, column-parallel materialise (3.2x) ([#355](https://github.com/vig-os/tessera/pull/355))
- *(io)* parallel blob hash via blake3 update_mmap_rayon (one native call) ([#237](https://github.com/vig-os/tessera/pull/237))
- *(io)* streaming-write throughput harness (size your DAQ ingest rate)
- *(io)* runnable doctest for warp_world (ADR-0030 §5 deformable warp apply)
- *(io)* gated doctest for to_coo (docs-as-tests coverage)
- *(io)* gated doctest for downsample_max_3d (docs-as-tests coverage)
- *(io)* gated doctest for table_chunk_index (docs-as-tests coverage)
- *(io)* gated doctest for array_chunk_index (docs-as-tests coverage)
- *(io)* array_chunk_index edge-chunk regression + close review gap
- *(#221-B)* chunk-index leaf granularity measured — overhead vs pruning
- *(#221-A)* sparse dense-vs-COO crossover — measured; ADR-0031 §5 reframed
- *(io)* cross-substrate comparison vs bare Zarr/Vortex ([#143](https://github.com/vig-os/tessera/pull/143))
- *(io)* .tsra-vs-bare-codec comparison — container tax + 3-D ROI (#206, #143)
- *(io)* commit concrete .tsra conformance test vectors (P8 prep, #211)
