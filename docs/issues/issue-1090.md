---
type: issue
state: open
created: 2026-12-02T18:03:58Z
updated: 2026-12-02T18:03:58Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1090
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-02T23:51:06.671Z
---

# [Issue 1090]: [feat(io): image codecs for 2D RGB histology arrays — JPEG XL (incl. lossless JPEG recompression), with JPEG/HTJ2K interop](https://github.com/vig-os/tessera/issues/1090)

## Request
Add **image codecs for 2D RGB histology arrays** (whole-slide pyramids, `uint8`, YXC or CYX) to the array path, alongside pcodec and zstd. The main one is **JPEG XL**.

## Why
pcodec is the right codec for smooth numeric volumes (CT/PET int16). It is the wrong one for decoded photographic RGB:
- WSI sources (Hamamatsu NDPI, Aperio SVS, DICOM-WSI) are **already JPEG / JPEG 2000 compressed**.
- After the decode-once hand-off in #1054, the pixels carry JPEG quantisation noise plus sensor noise. A lossless generic codec has to keep all of it.
- Measured in a downstream project (MorePET/dogplet-histo): a 13-slide FAP-IHC NDPI batch is ~17 GB as source and ~166 GB as lossless blosc-zstd OME-Zarr, about 10× larger. pcodec is not expected to fix this (not benchmarked).

## Requested codecs, by priority
1. **JPEG XL lossless JPEG recompression** (reversible transcoding of the original JPEG bitstream, without decoding). It is bit-exact to the source pixels and typically about 20% smaller than the JPEG. That makes it the natural fit for tessera's pixel-identity and provenance model (#965): it skips the decode-once hazard of ADR-0056 §5 H2 instead of working around it. It needs tile/chunk alignment between the source JPEG tiles and the array chunks; the ingest must state when that holds and fall back explicitly when it doesn't.
2. **JPEG XL lossless (modular)** for RGB arrays that are not JPEG-sourced.
3. **JPEG XL lossy, with a declared quality or distance** recorded in the product metadata as an explicit lossy derivation. It is never the default, and a migration/equivalence record (#965) is required.
4. Interop codecs worth evaluating: **JPEG baseline pass-through** and **HTJ2K / JPEG 2000** (DICOM-WSI transfer syntaxes; relevant to #966 export).

## Constraints to settle (ADR)
- **Cross-arch determinism:** today's codecs are deterministic per ADR-0023. State which JPEG XL modes are deterministic across encoders and versions (lossless transcoding should be; lossy is likely encoder-version dependent). Pin the encoder, or seal on the decoded-pixel hash.
- **Reader support:** Rust/WASM decode (e.g. jxl-oxide) for browser and kit viewers; zarr v3 codec id and metadata interop with OME-Zarr readers.
- **Relation to #779:** media columns carry per-row `image/jxl` blobs. This request is about *array chunks*. Keep the two consistent.
- **Relation to #1054 and #394:** pyramid carry-through should be able to keep source JPEG tiles (option 1) rather than always decode, then re-encode.

## Acceptance (proposed)
- A bench on a real WSI pyramid, reporting:
  - size vs source;
  - decode latency per tile (native and WASM);
  - bit-exactness for the lossless modes;
  - PSNR/SSIM for the lossy mode.
- Codec choice is recorded per array in the product metadata, and verified on seal.

The downstream project uses OME-Zarr + JPEG XL directly as an interim MVP and will migrate to `.tsra` once this lands.

