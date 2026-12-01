---
type: issue
state: open
created: 2026-11-30T20:49:55Z
updated: 2026-12-01T17:09:55Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1054
comments: 1
labels: feature, area:imaging, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:25.849Z
---

# [Issue 1054]: [feat(ingest): OME-Zarr v3 store (bioformats2raw) → multiscale array product with pyramid carry-through (WSI, then general N-D)](https://github.com/vig-os/tessera/issues/1054)

## Motivation

Whole-slide-imaging (WSI) ingest for histology: the input shape is a lossless OME-Zarr v3 store
written by `bioformats2raw` from Hamamatsu `.ndpi` (JPEG-in-TIFF, 64-bit offsets), later `.svs` /
`.mrxs`. The store already carries the vendor pyramid, channel axes, scale/translation per level
and `mpp` (microns per pixel) in its `coordinateTransformations`. The ingest need is to carry the
store through into a sealed `.tsra` as **one array product with a multiscale pyramid**, RGB `uint8`
`[y, x, c]`, with `mpp` captured in `world_frame` (ADR-0030 §1).

This is distinct from the three related open issues:

- **#394** (TIFF / OME-TIFF → array, source-pyramid carry-through) — about the **TIFF** container;
  explicitly rejects JPEG-in-TIFF from the normalising path (ADR-0056 §5 H2) and routes it to
  `ingest blob`. The bioformats2raw hand-off steps around exactly that hazard by decoding JPEG once,
  outside tessera, into a lossless OME-Zarr. Tessera then ingests the Zarr, not the TIFF.
- **#287** (ADR: OME-NGFF at the array layer, not OME-Zarr as the format) — declares the posture at
  the **output / store-facade** side (`tsra serve` → NGFF). Not an input-ingest route.
- **#393** (directory-shaped sources — layout detection → one array product vs a collection). Lists
  "microscopy acquisitions" but names no OME-Zarr case in its P0/P1/P2.

So no open issue owns "ingest an OME-Zarr v3 store as the normalising input to a Tessera multiscale
array product".

## What exists today

- **Array pyramid builder** — `tessera pyramid <in.tsra> <block> --out <out.tsra>` builds a
  pyramid of 2x downsampled levels of a 3-D volume
  (`tessera/crates/tessera-cli/src/nav.rs:1562-1618`). The source identity flows through a
  `derived_from` edge with `content_hash` pinned to the parent's seal (nav.rs:1570-1575,
  1600-1605). It does **not** today accept a pre-built source pyramid — it rebuilds the levels
  from level 0.
- **OME-Zarr multiscales export** — `ArraySpec::ome_zarr_multiscales(levels)` emits the NGFF 0.4
  `multiscales` metadata per level from the base affine, derived from `world_frame`
  (`tessera/crates/tessera-core/src/block/array.rs:260-324`, ADR-0030 §3). This is the **export**
  direction.
- **Array codec** — pcodec / zstd, per-chunk, cross-arch deterministic
  (`tessera-io::array::array_block`, ADR-0023). RGB `uint8` writes today via `ArraySpec::new(shape,
  "uint8")` and the `codec` knob on the Python Builder / Rust API.
- **world_frame** — the `(affine, convention, unit, space)` descriptor already parses `scale` +
  `translation` and derives per-level transforms (ADR-0030 §1-§3). The OME-Zarr input side would
  read the same triplet back out of the source store's `coordinateTransformations`.
- **Blob preservation** — `tessera ingest blob` streams multi-GB files bit-faithfully (ADR-0038,
  `tessera-ingest/src/blob.rs:124` `to_blob_product_streaming`). A raw `.ndpi` can ride alongside the
  OME-Zarr-ingested product with a `derived_from` edge.

## What's missing

An ingest backend that reads an OME-Zarr v3 directory store and produces a tessera **array product
with a pyramid**, specifically:

1. **Zarr v3 reader** on the ingest side — read each `multiscales/0/0`, `/1`, ... level's chunks,
   re-encode them as tessera array blocks under one product (one block per level, via the pyramid
   block-naming convention, `tessera-core/src/block/name.rs:pyramid_level_name`). Keep the
   bioformats2raw pyramid exactly (carry-through), do **not** rebuild it from level 0 — the
   pathologist reads level 3, and rebuilding the pyramid would change the pixels (#394 pitfall
   restated for OME-Zarr).
2. **Axes + spatial referencing** — map NGFF axes `[y, x, c]` (or `[c, y, x]`) onto
   `ArraySpec.axes` + `world_frame`; the per-level scale / translation reads into the base
   `affine`, and the pyramid derivation picks up the rest (ADR-0030 §3). `mpp` lands as `scale[y] /
   scale[x]` with `world_frame.unit = "um"` (UCUM, ADR-0030 §1).
3. **Generation record** — the decoder as a sealed recipe fact (ADR-0056 §6a, `ingest_decoder` key):
   bioformats2raw version, libjpeg flavour, blosc profile. This is how the proposal sidesteps the
   JPEG-in-TIFF cross-host hazard (ADR-0056 §5 H2) — JPEG is decoded **once, outside tessera**, and
   the decoder identity is pinned in the seal.
4. **Primitive verb surface** — `tessera ingest array <ZARR_STORE> --from ome-zarr` (ADR-0056 §4, the
   one-axis verb) rather than a vendor verb. A `wsi` cookbook recipe
   (`tessera/docs/examples/ingest-ge-listmode.toml` as the model) wraps the common flags.
5. **Optional: a `derived_from` edge** back to a sibling-sealed `blob` of the raw `.ndpi`, so the
   full chain `ndpi → ome-zarr → tsra` is in the sealed provenance graph (ADR-0048 single
   merkle-rooted reference).

## Pitfalls

- **Pyramid carry-through vs rebuild** — the write path today rebuilds from level 0
  (`build_pyramid`, nav.rs:1562). Accepting a pre-built pyramid as input needs a separate code path
  that takes the source level bytes as-is (after re-encode to pcodec), never averages them.
- **Channel axis placement** — NGFF `[c, y, x]` vs OME-NGFF's `[y, x, c]` for RGB; `ArraySpec.axes`
  must record which, so an exporter (#583 `to_ome_zarr_store`) round-trips.
- **Non-WSI OME-Zarr** — a 5-D `[t, c, z, y, x]` microscopy OME-Zarr is a legitimate input too; the
  issue's P0 is WSI (RGB `[y, x, c]`), with P1 as the general N-D case.
- **mpp unit** — most WSI records `mpp` in micrometers (NGFF `micrometer`). The `world_frame.unit`
  must match (`ArraySpec::ome_zarr_multiscales` reads `world_frame.unit` straight through,
  array.rs:286-324), otherwise the export of a slide product would call `mm` what is actually `um`.
- **Label / macro images** are an OME-Zarr multiscales-group sibling; the #394 pitfall ("burned-in
  patient id") applies — do not silently ingest them as extra levels. Opt-in flag only.

## Acceptance criteria

- [ ] An OME-Zarr v3 store written by bioformats2raw from a public lossless `.ndpi` round-trips
      into a sealed `.tsra` with **N array blocks** (one per pyramid level) under a single product,
      with `derived_from` set to the source.
- [ ] Per-level bytes are **carried through** (not rebuilt): a pixel diff between level `k` of the
      input store and the decoded tessera block at the same level is bit-exact for the lossless
      lanes.
- [ ] `tessera inspect <out.tsra>` shows `world_frame.unit = "um"` and the base `affine` encodes
      the NGFF `scale` + `translation`.
- [ ] The generation record carries `ingest_decoder` naming the bioformats2raw version and the
      Zarr v3 codec stack (ADR-0056 §6a).
- [ ] Cross-arch `content_hash` equality on the lossless-only fixtures (the gate ADR-0056 §5
      names).

## References

- #394 (TIFF / OME-TIFF source pyramid carry-through — the sibling route via `blob` for JPEG)
- #287 (OME-NGFF at the array layer; store-facade export)
- #289 (virtual chunk refs — read-time variant)
- #290 (Icechunk interop bridge — adjacent snapshot-level route)
- #393 (directory-shaped sources — the detection umbrella)
- #583 (`Reader.to_ome_zarr_store` — the symmetric export adapter)
- ADR-0028 (multiscale pyramid) · ADR-0030 §3 (per-level transforms are derived)
- ADR-0023 (array block = Zarr v3 + pcodec) · ADR-0038 (blob preservation)
- ADR-0056 §4 (primitive verb axis), §5 H2 (lossy tile codec hazard), §6a (decoder as a recipe fact)

Refs: #394

---

# [Comment #1]() by [gerchowl]()

_Posted on December 1, 2026 at 05:09 PM_

ADR-0068 is Accepted (owner, 2026-12-01; PR #1059). Step 0 is #454. The ordered implementation steps:
- step 0a: #1063
- step 0b: #1064
- step 0c: #1065
- step 1: #1066
- step 2: #1067
- step 3: #1068
- step 4a: #1069
- step 4b: #1070
- step 5a: #1071
- step 5b: #1072
- step 5c: #1073
- step 5d: #1074
- step 6a: #1075
- step 6b: #1076
- step 6c: #1077
- step 7: #1078
- step 8: #1079
- step 9: #1080
- step 10: #1081
- step 11: #1082
- step 12: #1083
- step 13: #1084

#1054 stays open until the last step lands.

