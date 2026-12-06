---
type: issue
state: open
created: 2026-12-02T18:03:58Z
updated: 2026-12-05T19:46:28Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1090
comments: 2
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-06T09:52:23.609Z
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

---

# [Comment #1]() by [gerchowl]()

_Posted on December 3, 2026 at 08:40 AM_

Ran a focused spike on image codecs for RGB histology tiles, synthetic
data only (H&E-like value noise + nuclei, uniform noise, gradient).

Env (macOS arm64, nixpkgs): `cjxl`/`djxl` v0.12.0 (libjxl, NEON, Clang
21.1.8), libjpeg-turbo 3.1.4.1, CPython 3.14.7, imagecodecs 2026.6.26,
numcodecs 0.16.5, numpy 2.5.2, zstandard 0.25.0.

### 1 Lossless JPEG recompression: bytes vs pixels

54 JPEGs: `-quality {75,90,95} -sample {1x1,2x1,2x2}`, 256 & 512 px.
`cjxl --lossless_jpeg=1` then `djxl`.

- **Reconstruction: 54/54 byte-exact** (`sha256(djxl(jxl)) ==
  sha256(jpg)`). jbrd preserves the bitstream.
- **`djxl → PNG` vs `djpeg -dct int +fancy`** (frac differ, max level):
  tissue q90 4:4:4 → 0.75, max 22–26; tissue q90 4:2:0 → 0.54, max 4–5;
  noise q75 4:4:4 → 0.92, **max 112**.
- **libjpeg-turbo variants vs `-dct int +fancy` baseline**:
  `-dct int -nosmooth` 0–7% (≤2); `-dct float` ~3% (≤3); `-dct fast`
  ~65% (≤3). libjpeg-turbo's own variants agree to ≤3 levels; libjxl's
  direct pixel decode disagrees by **up to >100 levels** on adversarial
  4:4:4 noise. Reproduces and amplifies the earlier ~48% / 27–42 levels
  observation.

### 2 Size (median JXL/JPEG ratio, all 54 tiles)

| q | 4:4:4 | 4:2:2 | 4:2:0 |
|---|---|---|---|
| 75 | 0.594 | 0.640 | 0.647 |
| 90 | 0.569 | 0.622 | 0.631 |
| 95 | 0.561 | 0.606 | 0.615 |

→ **~35–44% extra savings on top of JPEG at zero pixel cost** (reconstructed
JPEG is byte-equal). tissue_512 q90 4:2:0 reference: raw 786 432 B · JPEG
120 588 · JXL-jbr 96 396 · JXL modular lossless on raw 451 414 ·
zstd(19) raw 550 553. Modular lossless remains the right tool for
**non-JPEG** RGB. Timings 512 px (min of 3, s): cjpeg 0.005, djpeg
0.006, cjxl --lossless_jpeg 0.019, djxl → JPEG 0.015, djxl → PNG 0.027,
`cjxl -d 0 -e 7` 0.255, zstd(19) 0.035.

### 3 Determinism

5 back-to-back runs: `cjxl --lossless_jpeg=1`, `djxl → JPEG`, `djpeg
-dct int`, `djpeg -dct fast`, `cjxl -d 0 -e 7` — all single-hash
sha256, deterministic on this host. Libjxl's
`JXL_DEC_JPEG_RECONSTRUCTION` guarantees reconstructed **bytes**
"identical to the JPEG codestream" (api_decoder.html); it does **not**
specify pixel equivalence with any JPEG decoder. Pin the decoder.

### 4 Ecosystem

- `imagecodecs.jpegxl_encode_jpeg` / `_decode_jpeg` exist since v2023.7.4
  (CHANGES.rst #78). _(Unverified)_ nixpkgs 2026.6.26 build has
  `JPEGXL.available = False` so both raise `DelayedImportError` here —
  likely a nix packaging gap; PyPI wheels ship libjxl.
- `imagecodecs.numcodecs.Jpegxl` (`codec_id = "imagecodecs_jpegxl"`)
  consumes a numpy array; **does not expose `lossless_jpeg`**, so it
  cannot pass a JPEG bitstream through a zarr chunk unchanged.
- zarr-extensions registers only `jpeg`
  (<https://github.com/zarr-developers/zarr-extensions/tree/main/codecs/jpeg>,
  name MUST be `jpeg`). Open RFC: "Jpegxl codec"
  <https://github.com/zarr-developers/zarr-extensions/issues/70>;
  related `cgohlke/imagecodecs#144`. Neither covers JPEG-bitstream
  pass-through.
- numcodecs.js (<https://github.com/manzt/numcodecs.js>): only
  blosc/gzip/lz4/zlib/zstd. zarrita.js leans on it — custom codec
  required for the browser.
- jxl-oxide reconstructs JPEG via `jxl-jbr` (closed #16) and ships
  `jxl-oxide-wasm`. Open reconstruction bugs: #519 (subsampled
  progressive), #508/#511/#512 (DHT), #510 (CfL), #529 (uncapped
  Brotli OOM). WASM reconstruction **not yet production**.

### 5 Design proposal

Core: **JPEG bytes have a canonical form; JPEG pixels do not.** Pin the
decoder.

- `tsra.jpeg` — raw JPEG tile pass-through (one JPEG codestream per
  chunk).
- `tsra.jxl-jbr` — JPEG XL with jbrd. Decode = reconstruct JPEG bytes →
  pinned decode. Optional `fast=true` preview path for thumbnails only
  (not sealed).
- `tsra.jxl` — JPEG XL modular lossless for non-JPEG RGB.
- Numeric arrays unchanged (`tsra.pcodec`); ambiguity is JPEG-specific.

**Pinned decoder** in `.tsra` metadata:
`library=libjpeg-turbo (>=3.0.0, vectors @3.1.4.1), dct_method=int
(JDCT_ISLOW), upsampling=fancy, rgb_convert=default, out_space=RGB`.
`-dct int + fancy` is the libjpeg-turbo default and the strictest
anchor across its variants (§1).

**Seal hashes**: (1) `jpeg_bitstream_sha256` on reconstructed JPEG bytes
— decoder-independent, catches jbrd bugs before pixels; (2)
`canonical_rgb_sha256` on pinned-decoder RGB — binds the pixel
contract. `tsra.jxl`: one array hash only.

**WASM viewer**: libjpeg-turbo-wasm (mozjpeg/Squoosh lineage) for the
pinned path. jxl-oxide-wasm reconstructs jbrd → bytes → hand to
libjpeg-turbo-wasm. Seal verification mandatory until the jxl-oxide
jbrd bugs close.

### Open questions

- Pay ~34 ms/512 tile at read, or cache canonical RGB (defeats ~40% win)?
- File `jpegxl-jbr` codec RFC against zarr-extensions (extending #70)?
- Ship a fixture + verifier that locks `canonical_rgb_sha256` across
  supported libjpeg-turbo versions?

### Reproduce (synthetic only)

Python env: nix `python3.withPackages (numpy imagecodecs numcodecs
pillow zstandard) + libjxl + libjpeg_turbo`. Scripts kept in a local
`tessera-jxl-spike/` scratch dir.

```
nix-shell --run 'python3 -I gen_tiles.py --out tiles'
nix-shell --run 'python3 -I bench.py --tiles tiles --out results'
nix-shell --run 'python3 -I summarize.py > results/summary.md'
nix-shell --run 'python3 -I determinism.py | tee results/determinism.txt'
```


---

# [Comment #2]() by [gerchowl]()

_Posted on December 5, 2026 at 07:46 PM_

Consumer requirement from a WSI pipeline that already stores canonical level-0 RGB as lossless JPEG XL per chunk (OME-Zarr v3 today, aiming at a `wsi` 1.0.0 product per ADR-0068):

1. **Chunk passthrough.** When the source store's chunks are standalone JPEG XL codestreams (lossless, or lossless JPEG recompression), the array writer should be able to keep those codestreams byte for byte as the block's chunk payloads under a registered `tsra.jxl` / `tsra.jxl-jbr` codec id, instead of decoding and re-encoding through pcodec. ADR-0068 §3 currently promises only decoded-sample equality and fixes pcodec; for RGB histology that re-encode is lossless but several times larger than the JXL bytes it replaces. With passthrough, moving such a store into `.tsra` is a block exchange plus verification (decode every chunk once and compare), not a re-encode.
2. **Declared chunk shape.** ADR-0068 fixes canonical chunks at `[min(256,y), min(256,x), c]`. Please make the chunk shape a declared, recorded parameter of the `wsi` product (constraint: spatial extents a multiple of 256, which matches JXL's internal 256×256 groups), with 256 as the default. Larger chunks (512, 1024) trade fewer objects and slightly better compression against coarser random access, and the right value depends on the viewer and the access pattern. A fixed 256 forces either our store to 256 or a re-chunk at import.
3. **Generated levels.** Some producers derive every level ≥ 1 themselves from level 0 with a documented filter, never carrying vendor levels. The recipe's level mapping should be able to record "generated by the producer, filter id + version" distinctly from "carried from vendor" and from Tessera's own generated pyramid, so the import keeps those levels as-is rather than refusing or regenerating them.
4. **Original sealing.** The vendor original is sealed first as an ADR-0038 blob product and referenced by `derived_from`. Multi-GB originals make bounded-memory streaming (#231) a practical prerequisite.

Related: #1054 (OME-Zarr v3 ingest), #1091 (codec governance: these ids would be lossless-by-default members of the pinned allowlist).


