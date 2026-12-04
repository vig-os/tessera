---
type: issue
state: open
created: 2026-12-03T09:18:20Z
updated: 2026-12-03T09:18:20Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1092
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-04T02:50:29.708Z
---

# [Issue 1092]: [Spike: hierarchy-aware multiscale storage — residual/delta pyramids with unity-chunk skipping vs independent levels (JPEG 2000 / JXL progressive / Laplacian + pcodec)](https://github.com/vig-os/tessera/issues/1092)

## Question (owner, 2026-12-03)
Standard multiscale stores (OME-Zarr, NDPI/SVS-style pyramids) **compress every level independently**. Can the hierarchy itself carry the compression: coarse level + **delta/residual maps** per finer level, with areas that are 'unity' (finer = upsampled coarser, e.g. glass background) skipped, and only differing sub-areas written ('overwrite a sub-area on the next level')?

## Prior art to ground (spike; verify each)
- **Laplacian pyramid coding** (Burt & Adelson 1983): coarse image + per-level residuals. Exactly this idea.
- **JPEG 2000:** a wavelet codestream is natively multi-resolution, so all pyramid levels come from one codestream. Used in DICOM-WSI and some SVS files.
- **JPEG XL:** a progressive DC (1:8) plus AC refinement; the modular 'squeeze' transform is a Haar-like multi-resolution scheme. A downscaled view decodes from a prefix.
- **Quadtree / sparse residual chunks:** a chunk is stored only if its residual is non-zero, beyond a tolerance for lossy, or exactly for lossless. Zarr's missing-chunk = fill-value semantics already give 'unity skip' for free.

## Design questions for tessera arrays
1. **Canonical vs derived levels.**
   - Only the finest level is source data. For WSI it is ideally kept as `tsra.jxl-jbr` (#1090).
   - Coarser levels are *derived* and regenerable from the canonical level plus the recorded resampling.
   - Policy option: derived levels may be stored compactly (even lossy, as display caches) **if marked `derived` with provenance**, while the canonical level stays lossless (#1091).
2. **Residual pyramid for lossless arrays:** canonical = coarse + Σ residuals; decode = upsample + add. Pros: the pyramid costs ~0 extra; unity regions are skipped. Cons: decoding a fine chunk needs its ancestor chunks (latency), and the upsampling filter is part of the decode contract and must be deterministic and integer-exact.
3. **Noise:** for *lossless* data, residuals in noisy 'empty' regions are not zero (sensor noise), so the unity skip only applies to truly flat data or under an explicit lossy/masked policy. Example: 'background outside the tissue mask → fill + noise statistics', which is lossy and flag-only per #1091.
4. **Numeric feature maps** (smooth fields, per-node statistics): a residual pyramid + pcodec on the residuals may beat independent levels clearly. Benchmark it.
5. **Learned / embedding-based compression** (neural codecs): lossy by nature, so research only and never default. Note it, don't pursue it.

## Spike deliverables
On synthetic and public data:
- size vs independent per-level storage, for RGB (JXL/JPEG 2000 progressive vs independent levels) and for numeric fields (residual + pcodec vs independent pcodec);
- random-ROI read latency;
- determinism of the upsampling contract;
- a recommendation and an ADR draft.

Related: #1090 (image codecs), #1091 (codec governance / lossless default), #1054 (OME-Zarr ingest with pyramid carry-through), #394.

