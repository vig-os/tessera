# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0-alpha.10](https://github.com/vig-os/tessera/compare/tessera-ingest-v0.1.0-alpha.9...tessera-ingest-v0.1.0-alpha.10) - 2026-12-08

### Fixed

- *(ingest)* harden lane resolution diagnostics and API notes

### Other

- *(ingest)* record the reviewed decoder identity event
- *(ingest)* wire lane identity into decoder classification
- *(ingest)* isolate malformed version refusals
- *(ingest)* resolve renamed lane dependency keys
- *(ingest)* separate backend resolution error paragraph
- *(ingest)* prepare fallible decoder and backend APIs
- *(ingest)* add fallible lane package resolution
- *(ingest)* type lane decisions and gate shared reasons
- *(ingest)* [**breaking**] classify decoder dependencies per lane

### Added

- Fallible declared-root, locked-edge, closure and version-free package-selector resolution (#1064, part 1).
  Unresolved or ambiguous packages return typed refusals; parse errors identify caller-supplied manifest paths.

### Changed

- **Decoder identity** (#1164): Arrow IPC and Parquet remove unexecuted `chrono-tz`, `phf` and `phf_shared`
  after the DataFusion 55 topology change. Arrow IPC also drops disabled compression pins; Parquet keeps its codecs.
  The shipped reader takes raw timestamp ticks, so decoded values, `id` and `content_hash` are unchanged.
  Arrow IPC digest changes from
  `blake3:3db1aede7b4889120279ff7c16327707e13526f9a49966988e6e24c83716dc10` to
  `blake3:c541a51be235cdc0900d2312e573e80327bf0ee0bc1163df34d732a909874808`.
  Parquet digest changes from
  `blake3:e59da98e348739271aec8c6b5e65430084f6a06529466e0f2ca35ef57667c9e8` to
  `blake3:4c641b6fb3ceb86042bebde082c6309abf6ff25dc87c97e0e41d6b382aa034e9`.
  Only the conformance records `ingest_parquet_scalars`, `ingest_parquet_nulls`, `ingest_parquet_floats`,
  `ingest_parquet_dictionary`, `ingest_parquet_plain_strings`, `ingest_parquet_tiny_row_groups` and
  `ingest_arrow_ipc_scalars` change their manifest seals and decoder triples. Other lane goldens and the
  twenty tracked `.tsra` products are unchanged.

- Compiled decoding/gate share declared-root identity classification; invalid identities refuse (#1064, part 2c).
  **Rust migration:** `resolve`/`closure` return `Result`; replace `lane_preimage_in` with
  `lane_preimage(&pkgs, &keyed_roots, &declaration) -> Result<String>`. Existing seal bytes are unchanged.
  Lock serde_json 1.0.157 to fix RUSTSEC-2026-0649/0650 reported by CI.

- **Breaking (Rust API):** `declared_lane_roots` returns `KeyedRoots` containing `(dependency_key, &Pkg)`
  pairs instead of package references (#1064, part 2b). Migrate root traversal to `map(|(_, pkg)| *pkg)`;
  retain the keys when constructing selector roots. Renamed keys use manifest version requirements to
  distinguish the owner's locked edges; zero or multiple matches return `DecoderResolution` (`RuleRefusal`).
  Bare package selectors still retain every copy; otherwise a unique dependency key selects its root.
  Key/package-name collisions refuse. No existing pre-images, decoder digests or corpus hashes change.

- **Breaking (Rust API):** decoder `version`, `feature_preimage`, `feature_digest`, `to_value` and
  `record_into`, plus `backends::backend_version`, return `tessera_core::Result` around their prior values
  (#1064, part 2a). Migrate callers with `?` before inspecting `Option` or using the returned value.
  Resolution refusals propagate to sealing and `info`; the current resolution and all sealed bytes are unchanged.

- **Breaking (Rust API):** `Pkg::deps` now contains source-qualified `Edge` values instead of tuples (#1064).
  Migrate `(name, version)` destructuring/construction to `Edge { name, version, source }`.
  Before part 2c, `resolve(name, Some(version))` returned `None` for ambiguous pairs instead of the first match.

- **Breaking Rust API:** decoder classification now takes an explicit lane; `LANES` replaces the global
  `IN_DIGEST`/`EXCLUDED` tables, and `lane_preimage`/`lane_preimage_in` require the lane argument (#1063).
  `classification` returns typed `Classification` decisions; lane membership uses typed package slices.
  Existing decoder pre-images, digests and corpus seals retain their exact `v2` bytes.

## [0.1.0-alpha.9](https://github.com/vig-os/tessera/compare/tessera-ingest-v0.1.0-alpha.8...tessera-ingest-v0.1.0-alpha.9) - 2026-12-06

### Added

- *(ingest)* [**breaking**] gate the DICOM and HDF5 decoders behind cargo features

### Fixed

- *(ci)* retain vendor decoder coverage alongside lean builds

### Other

- *(ingest)* keep vendor spec options build independent
- guard against subprocess spawns in HDF5 test binaries

## [0.1.0-alpha.8](https://github.com/vig-os/tessera/compare/tessera-ingest-v0.1.0-alpha.7...tessera-ingest-v0.1.0-alpha.8) - 2026-11-27

### Fixed

- *(ingest)* avoid inheriting HDF5 writer handles in tests
- honour TESSERA_MAX_THREADS everywhere; the wall-clock perf ratchet is opt-in ([#1031](https://github.com/vig-os/tessera/pull/1031))
- honour thread budgets and opt in to wall-clock ratchets
- *(io)* collection member file names are injective ([#1006](https://github.com/vig-os/tessera/pull/1006))
- *(ingest)* seal the linked decoder's version, not lockfile text

### Other

- encoded member names everywhere; wording; Python mismatch fallback
- *(ingest)* correct packaged decoder seal history and wrapping ([#1019](https://github.com/vig-os/tessera/pull/1019))
- *(ingest)* refresh the parquet decoder version example

## [0.1.0-alpha.7](https://github.com/vig-os/tessera/compare/tessera-ingest-v0.1.0-alpha.6...tessera-ingest-v0.1.0-alpha.7) - 2026-11-25

### Added

- [**breaking**] seal the stored canonical bytes (ADR-0066 A′ cutover)
- *(schema)* product schemas declare 64-bit string encodings and value ranges
- *(io)* writers emit the JCS form of every sealed JSON document

### Fixed

- *(schema)* drop the recon slice_thickness maximum a CT localizer exceeds

## [0.1.0-alpha.6](https://github.com/vig-os/tessera/compare/tessera-ingest-v0.1.0-alpha.5...tessera-ingest-v0.1.0-alpha.6) - 2026-11-19

### Added

- *(io)* [**breaking**] record the codec profile in every sealed table spec
- *(io)* [**breaking**] record the vortex edition in every sealed table spec

### Fixed

- *(ingest)* inspect every TOML table shape for an underflowing float, and fail closed
- *(ingest)* validate every NIfTI header value that feeds a seal, and stop advising a string a typed field cannot take
- *(core)* refuse NaN, infinity and loosely spelt numbers at every entry point
- *(ingest)* refuse a curated DICOM number a seal cannot hold, naming the tag
- *(ingest)* refuse an inexact integer in an ingest spec before any write
- *(core)* verify collections and embedded schemas over the parsed object
- *(ingest)* exclude twox-hash's rand from the decode-path audit
- *(core)* verify a manifest's seal over the object it parsed
- *(io,py,deps)* read a .tsra the one way every zip reader does (GHSA-m665-v7pm-7grj)

### Other

- *(corpus)* regenerate the table goldens for the vortex 0.93 format event
- *(deps)* [**breaking**] move vortex from the 0.75 fork to 0.93.0 on a rebased fork pin

## [0.1.0-alpha.5](https://github.com/vig-os/tessera/compare/tessera-ingest-v0.1.0-alpha.4...tessera-ingest-v0.1.0-alpha.5) - 2026-11-11

### Added

- *(io)* [**breaking**] write multi-block tables as marked <table>/NNNN leaves
- *(core)* add the ADR-0064 partition marker to TableSpec

### Fixed

- *(deps)* move parquet/arrow to 58.4.1 for thrift 0.23 (RUSTSEC-2026-0435)
- *(core,io,ingest,cli)* [**breaking**] validate block names into one type and join them by plain components only

## [0.1.0-alpha.2](https://github.com/vig-os/tessera/compare/tessera-ingest-v0.1.0-alpha.1...tessera-ingest-v0.1.0-alpha.2) - 2026-10-19

### Added

- *(ingest)* generic array ingest — NumPy .npy and .npz (ADR-0056 P1)
- *(ingest)* generic table ingest — tessera ingest table <PARQUET|IPC|CSV> ([#460](https://github.com/vig-os/tessera/pull/460))

### Fixed

- *(deps)* upgrade rustls and zip past RUSTSEC-2026-0346..0349/0367..0369
- *(ingest)* the arrow lane builds on its own, and the gate proves it
- *(ingest)* a decode-path package is (name, version), not a name
- *(ingest)* the decoder digest is per lane, carries each crate's source, and covers the whole decode path
- *(ingest)* NIfTI spatial units to mm, big-endian NIfTI-1, FSL qform cross-check ([#470](https://github.com/vig-os/tessera/pull/470))
- *(ingest)* close the five NIfTI decoder bugs and verify the .nii.gz gzip trailer ([#447](https://github.com/vig-os/tessera/pull/447))
- *(ingest)* seal the ADR-0058 recipe on the streaming path and surface it in inspect ([#453](https://github.com/vig-os/tessera/pull/453))

### Other

- *(ingest)* align the hdf-compound streaming slab to the dataset chunking ([#464](https://github.com/vig-os/tessera/pull/464))

## [0.1.0-alpha.1](https://github.com/vig-os/tessera/releases/tag/tessera-ingest-v0.1.0-alpha.1) - 2026-09-23

### Added

- *(ingest)* offline crypto-shred de-identification for DICOM (ADR-0047, #269) ([#279](https://github.com/vig-os/tessera/pull/279))
- *(ingest)* blob-series — multi-file series as one .tsra, a block per file (no tar) ([#328](https://github.com/vig-os/tessera/pull/328))
- *(ingest)* populate DICOM series world_frame + surface rescale ([#271](https://github.com/vig-os/tessera/pull/271)) ([#280](https://github.com/vig-os/tessera/pull/280))
- *(core+ingest)* land ADR-0058 generation-provenance on dev (supersedes #346) ([#415](https://github.com/vig-os/tessera/pull/415))
- *(dist)* static-HDF5 self-contained builds + cargo-dist broad channel ([#374](https://github.com/vig-os/tessera/pull/374)) ([#375](https://github.com/vig-os/tessera/pull/375))
- *(table)* Bool + Utf8 ColumnData — first-class boolean & string columns ([#354](https://github.com/vig-os/tessera/pull/354))
- *(ingest)* actionable non-image DICOM handling — route raw objects to blob ([#301](https://github.com/vig-os/tessera/pull/301)) ([#319](https://github.com/vig-os/tessera/pull/319))
- *(ingest)* dicom-series --rescale-mode global-int16 — quantitative PET per-slice rescale ([#300](https://github.com/vig-os/tessera/pull/300)) ([#317](https://github.com/vig-os/tessera/pull/317))
- *(ingest)* dicom-series --rescale-mode global-int16 — quantitative PET per-slice rescale ([#300](https://github.com/vig-os/tessera/pull/300))
- *(format)* self-contained .tsra — embed signature + ingest provenance as non-sealed aux/ members ([#259](https://github.com/vig-os/tessera/pull/259))
- *(ingest)* port curated DICOM tags to recon schema fields + full header to extra/ (PHI-scrubbed on de-id)
- *(provenance)* source-file integrity hashes + sealed producer stamp
- PHI hygiene (--source-label + dicom-series --deidentify) + sensitivity tier (ADR-0040 §1) ([#242](https://github.com/vig-os/tessera/pull/242))
- *(blob)* cloud-aware extract + verify-while-pack + opt-in parallel blake3 ([#234](https://github.com/vig-os/tessera/pull/234))
- *(schema)* recommended-field severity (warn tier) + generic ingest --meta ([#233](https://github.com/vig-os/tessera/pull/233))
- *(blob)* bounded-memory streaming ingest + extract (closes #231) ([#232](https://github.com/vig-os/tessera/pull/232))
- opaque blob/"junk" block — bit-faithful preservation of un-parsed vendor raw ([#229](https://github.com/vig-os/tessera/pull/229)) ([#230](https://github.com/vig-os/tessera/pull/230))
- *(ingest)* validate-on-seal — honor the fd5 schema contract at ingest
- *(ingest,cli)* declarative ingest engine + cross-block query over ingested multi-block listmode (goal pt1↔pt2)
- *(io,ingest)* multi-block listmode ingest — parallel encode + constant-memory >RAM (ADR-0026/0034 §3)
- *(ingest)* DICOM JPEG Baseline decodes pure-Rust + golden-hash lock — flip matrix row ✓
- *(ingest)* ADR-0026 §3 streaming HDF5 reader + flip GE-HDF5 row ✓
- *(ingest)* raw headerless binary reader + flip ingest row ✓ (NIfTI + raw)
- *(ingest)* NIfTI-1 reader → recon product with LPS world_frame ([#208](https://github.com/vig-os/tessera/pull/208))
- *(cli)* tessera ingest dicom / ge-hdf5 subcommands
- *(ingest)* GE-HDF5 2-photon listmode events ([#208](https://github.com/vig-os/tessera/pull/208))
- *(ingest)* GE-HDF5 listmode vendor-raw ingest ([#208](https://github.com/vig-os/tessera/pull/208))
- *(ingest)* PS3.15 de-identification — strip + verify PHI (P5, #207)
- *(ingest)* DICOM multi-slice series stacking → 3-D volume (P5, #207)
- *(ingest)* tessera-ingest crate — lossless DICOM → recon product (P5, #207)

### Fixed

- *(ingest)* --source-label also redacts the sealed blob filename ([#269](https://github.com/vig-os/tessera/pull/269)) ([#281](https://github.com/vig-os/tessera/pull/281))
- *(cli)* collection verify/ls resolve members by the sanitized name ([#323](https://github.com/vig-os/tessera/pull/323)) ([#339](https://github.com/vig-os/tessera/pull/339))
- *(ingest)* make the --spec collection engine atomic ([#302](https://github.com/vig-os/tessera/pull/302)) ([#318](https://github.com/vig-os/tessera/pull/318))
- *(ingest)* loud PHI warning when a DICOM ingest seals without --deidentify ([#269](https://github.com/vig-os/tessera/pull/269))
- *(ingest)* apply spec [product.metadata] before seal (was silently ignored)

### Other

- ADR-0057 Phase 0: `tessera info` + Gate B + drop static-hdf5 from the PR clippy matrix ([#404](https://github.com/vig-os/tessera/pull/404))
- *(#235)* PET/CT study migration shape — fine-grained --meta collection (recon + blob)
- *(ingest)* generic HDF5-compound reader — delete hardcoded Rec2p/Rec3p ([#222](https://github.com/vig-os/tessera/pull/222))
- *(ingest)* extract shared 2p/3p transpose helpers (prep ADR-0026 §3 streaming)
- *(adr)* ADR-0026 streaming chunked table writes for >RAM ingest
