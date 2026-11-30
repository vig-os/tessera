# ADR-0068 — Whole-slide images: built-in `wsi` schema and OME-Zarr v3 ingest

Status: **Proposed** (2026-11-30). Design only; no implementation claim.
Tracks [#1054](https://github.com/vig-os/tessera/issues/1054).
Owner decisions (2026-11-30): Tessera owns the built-in `wsi` slide-pyramid schema; consumers own their analysis
schemas. Alpha correctness takes precedence over compatibility; no migration verbs are introduced.

## Context

[dogplet-histo W4](https://github.com/MorePET/dogplet-histo/issues/4) needs histology slides, sealed raw sources,
physical pixel coordinates and reproducible analysis provenance. Its current OME-Zarr cache is regenerable;
the vendor acquisition remains the record. The owner resolves the earlier built-in-versus-consumer question:
slide images are a stable Tessera contract; cells, polygons, embeddings and feature tables remain consumer contracts.

[ADR-0023](0023-array-block-payload.md) supplies array payloads, not a slide product contract.
[ADR-0030 §1/§3](0030-spatial-referencing.md) supplies geometry and generated-pyramid transforms.
[ADR-0056 §3/§5 H2/§6a](0056-generic-ingest-normalise-vs-preserve.md) bounds normalisation and decoder provenance;
[ADR-0057](0057-ingest-topology-thin-waist-and-release-matrix.md) places it upstream of the encoding waist.
[ADR-0058](0058-generation-provenance-and-identity-inheritance.md) supplies generation and identity inheritance.

[#394](https://github.com/vig-os/tessera/issues/394) explains the pathologist-pixel constraint: a rebuilt level
changes what a pathologist reads. JPEG-in-TIFF remains excluded from Tessera's normalising TIFF route.
[#287](https://github.com/vig-os/tessera/issues/287) adopts NGFF at the array layer, preserving the sealed product
container. This decision adds an input route, not an OME-Zarr replacement for `.tsra`.

## Decision

### 1. A built-in product schema over existing array blocks

Register and embed `wsi` version `1.0.0`, maintained by Tessera. This is a product schema, not a new block primitive
or a subtype that automatically claims the generic `array` schema. Reuse shared array constraints; keep generic
`array` permissive for non-slide data. Schema declarations own requirements and sensitivity; validation mechanisms
own checking them. Any missing mechanism below must land before the ingest route can claim `wsi`.

| Required item | Contract |
| --- | --- |
| Product | `product = "wsi"`; embedded resolved schema; derived role |
| Image blocks | Exactly `N >= 1` array blocks `image/0` through `image/(N-1)`; no gaps or duplicate levels |
| Logical samples | All levels use C-order `[y,x,c]`, constant channel count and dtype; positive extents |
| Sample description | Required `sample_model`: `rgb`, `gray` or `multichannel`; required ordered `channel_names` |
| Geometry | Each image array has a slide-local `world_frame` in `um`, with explicit spatial-axis binding below |
| Source | At least one `sources` edge with role `derived_from` to the verified, sealed vendor `blob` product |
| Recipe | Non-empty generation config with `ingest_decoder`, upstream conversion attestation and level mapping |

For `rgb`, require logical `uint8`, `c = 3`, and channel names `R,G,B`. `gray` requires `c = 1` and accepts `uint8`
or `uint16`; `multichannel` accepts those two dtypes with explicitly declared channel identities, without RGB
colour interpretation. These are the initial supported formats. Reject RGBA, palette/packed colour, signed,
floating, boolean, complex and object samples in this route. Other numeric formats already supported by the
array primitive remain valid generic arrays; expanding `wsi` formats belongs to #1054 after fixtures and review.
Do not infer RGB from three channels or apply colour conversion, ICC rendering, intensity rescaling or averaging.

Metadata `channel_names` is required and must match `c`. `scanner_manufacturer`, `scanner_model` and
`objective_power` are recommended, optional if absent upstream, tier `public`, with manufacturer/model inheritable.
`scanner_serial` is optional, tier `coded`, inheritable; `acquired_at` is optional, tier `sensitive`, inheritable.
`slide_id` is optional, tier `identifying`, inheritable. No fabricated scanner defaults. Unknown vendor fields stay
unclassified (`unknown`), never automatically public; do not copy free-text descriptions or OME-XML wholesale.
Scanner metadata does not supply a second spacing authority. Patient identity is not required by `wsi`.

The vendor edge uses ADR-0048's `{role, reference, content_hash}` shape: `reference` identifies the source lineage
and `content_hash` pins its seal using the existing provenance API, not a file-byte digest in that slot.
Verify the source is a sealed blob before writing; refuse absent/unverified parents. This deliberately strengthens
#1054's optional-source wording for products claiming `wsi`. It does not require the blob to be inside the output
file. Seal an `.ndpi` first using the existing streaming blob path; ingest never decodes it itself.
Multi-file vendor acquisitions need a separately agreed preservation contract under #393 before this route accepts
them as a single-file source. Do not claim an `.mrxs` thumbnail alone preserves an acquisition.

### 2. Spatial binding, physical spacing and source-level geometry

Amend ADR-0030 §1/§4 for planar colour images: add an explicit `ArraySpec.spatial_axes` declaration, required as
`["y","x"]` by `wsi`. These names bind the first two index columns of the existing 3×4 affine, in that order;
the third column is a unit slide-normal completion. Spatial calls pass `[i_y,i_x,0]`, never `[i_y,i_x,i_c]`.
The normal is perpendicular to the two in-plane columns, preserving a non-degenerate frame. It is a coordinate
completion, not measured section thickness or a z sample axis. Retain the existing three-spatial-axis convention
for volumetric arrays; explicit binding must be honoured by readers, validators and exporters before `wsi` ships.

For axis-aligned NGFF scales `s_y,s_x` and translations `t_y,t_x` converted to micrometres, the affine is:

```text
[ 0    s_x  0  t_x ]
[ s_y  0    0  t_y ]
[ 0    0   -1   0  ]
```

Set `convention = "LPS"` and `space = "scanner"`; these are slide-local coordinates, not registration into a
patient's anatomical frame. `mpp_y` and `mpp_x` are the norms of the bound affine columns. Display them in inspect;
do not seal duplicate `mpp` metadata. Normalize NGFF spatial units (`micrometer` → UCUM `um`); convert other
recognized metric units deterministically. Missing, unknown or inconsistent physical units/scales are errors,
not a guess from objective power. Require finite positive scales, finite translations and a non-degenerate frame.

Compose declared dataset and group scale/translation transforms in NGFF order, accounting for axis permutation;
channel coordinates are not spatial translations. Require channel transforms to be identity. Reject unsupported
transform kinds, non-singleton time/z dimensions and ambiguous axes. Squeeze declared singleton t/z axes with an
explicit sealed transform record; reorder `[c,y,x]` to `[y,x,c]` without changing samples. Already interleaved input
is accepted only when its declared axis semantics are explicit; it is not assumed to be standard NGFF axis order.

Amend ADR-0030 §3 for **imported** pyramids: each level's own `world_frame` is authoritative and stored on that
array, once. Derived downsample factors are `d_y(k) = mpp_y(k)/mpp_y(0)` and similarly for x. They need not equal
`2^k`, be integers, or match each other. Require factors >= 1, non-decreasing in both axes, with at least one
strict increase per successive level; dimensions must not increase. Constant c and the same frame are mandatory.
Translations remain exactly the source translations; dimensions do not determine scale or a centroid offset.
A mismatched crop origin must not be silently replaced by ADR-0030's generated-pyramid formula.

The ordered recipe level mapping names source dataset paths and destination blocks, not duplicate transforms or
factors. Numeric ordering comes from the NGFF datasets list, not lexicographic directory order. Readers derive
factors from these actual frames. `WorldFrame::at_level` and `ArraySpec::ome_zarr_multiscales(levels)` currently
assume generated 2× volumetric levels; neither may be applied to imported WSI. Factor-aware dispatch is a shipping
prerequisite; #583 owns export symmetry, including channel axes and actual per-level transforms.

Use the existing `pyramid_level_name("image", k)` convention, including `image/0`, and existing pyramid grouping,
integrity and level-0 removal rules. [#693](https://github.com/vig-os/tessera/issues/693) concerns an older naming
fixture, not a naming precedent to reproduce. [#956](https://github.com/vig-os/tessera/issues/956) requires orphan
checks over the removal cascade, including indexes attached to derived levels; WSI must exercise that same path.
`tessera pyramid` remains a generated 3-D max-fold operation, not the WSI importer; refuse attempts to rebuild a
`wsi` with that operation. It must never downsample c as if it were a spatial axis.

### 3. OME-Zarr v3 ingest and deterministic re-encoding

Use the primitive surface `tessera ingest array <STORE> --from ome-zarr --product wsi`, with explicit image-group
selection when more than one image exists, a verified source-product reference, and an upstream conversion
attestation in the ingest spec. No `ingest wsi` or vendor verb. The cookbook assembles these inputs and flags;
CLI option spelling for source/spec selection must reuse the existing ingest surface when implemented.

Initial input is a local Zarr v3 directory containing OME-NGFF 0.5 image metadata, as described by the
[OME-Zarr specification](https://ngff.openmicroscopy.org/0.5/). Read `zarr.json` attributes and declared datasets,
including bioformats2raw's series grouping; do not hardcode a `multiscales/0/0` filesystem path. Reject Zarr v2,
undeclared NGFF versions, remote stores and ambiguous image selection in this first route.

Accept explicitly supported lossless stacks: bytes/endian handling and transpose, optionally followed by gzip,
zstd, or Blosc with lz4/zstd/zlib/blosclz and declared shuffle settings. Unknown codecs, lossy codecs, storage
transformers and sharding are errors until individually covered under #1054. Decode each source level independently,
normalize layout, then re-encode through `ArrayData` → `tessera-io` array writer using fixed pcodec and canonical
chunks `[min(256,y),min(256,x),c]`, no sharding. Logical `uint8` uses the existing lossless u16 storage widening
(#418), so ADR-0023's original native-dtype restriction is not a blocker. Reader narrowing restores exact bytes.
No source compressed chunk bytes are promised to survive: the guarantee is decoded logical sample-bit equality
at every level after reversing the declared axis permutation, including edge chunks and fill values.

Fix output codec options, chunk shape, key order/framing, metadata normalization, block order and schema version.
Input chunk scheduling, directory enumeration and worker count must not affect output. Decode omitted chunks
according to the declared fill value; malformed or unreadable present chunks are errors, never filled over.
Reject a changing source store; require a finalized, read-only snapshot during the operation. Validate metadata
before reading payloads; process bounded chunk windows with disk staging rather than materializing a slide in RAM.
Failure leaves no published output. Reuse the existing atomic write-session/finalization path.

`content_hash` equality is tested on the same supplied lossless Zarr snapshot across architectures and feature
sets. Re-running vendor JPEG conversion is a different upstream experiment and carries no pixel-equality claim
(ADR-0056 §5 H2). Source compression settings can differ while canonical pixels agree; source inventory and
conversion provenance can consequently change the manifest seal even when encoded array content agrees.

### 4. The sealed conversion recipe is honest about two decoders

Under ADR-0056 §6a and ADR-0058, `generation.config.ingest_decoder` is the mechanically derived triple
`{name, version, features}` for Tessera's OME-Zarr decode lane: exact pinned reader version and digest of the
resolved decode-relevant dependency sources/features, including the enabled codec implementations. Extend the
existing per-lane decode-path classification gate; do not hand-type the triple or let user config override it.
Feature availability changes supported inputs, never output encoding or the triple of an unrelated lane.

Separately require `generation.config.upstream_conversion`: bioformats2raw and Bio-Formats versions, selected
series, exact conversion options, libjpeg implementation/version when used, source codec and output Zarr codec
configuration (including Blosc implementation/version/profile), and whether levels were vendor-carried or generated.
This is a supplied converter attestation, not something Tessera can discover from pixels. Missing required upstream
facts are actionable errors; unused decoder entries are explicitly marked not applicable. Seal a digest over the
consumed store's sorted relative keys and raw value digests, plus the ordered level mapping and layout transforms,
in the recipe to bind the exact intermediate to the conversion claim. Host, wall-clock and temporary absolute
paths stay out of the seal. The sealed vendor edge plus this inventory records the two-stage derivation without
requiring the regenerable cache to become a second record product.

The [bioformats2raw documentation](https://github.com/glencoesoftware/bioformats2raw#converting-an-existing-pyramid)
says its default rebuilds levels; use `--use-existing-resolutions` for vendor carry-through and verify reader support.
That option can still generate levels if none exist. Record generated versus carried levels truthfully; Tessera
preserves the supplied Zarr levels in either case. Never label generated input as a proven vendor pyramid.
Recording libjpeg identifies the upstream choice; it cannot make JPEG decoding cross-host deterministic.

### 5. Placement and feature topology

Add `tessera-ingest::ome_zarr`, gated by additive `ome-zarr`; the CLI forwards that feature and `full` includes it.
Place format recognition, NGFF metadata, source codec decode and canonicalization there. Reuse existing spec
backend dispatch, error taxonomy, provenance and write sessions. Extend core only for schema/binding/validation
mechanisms; array encoding and seal remain in `tessera-io`. No Arrow dependency for this lane, no format crate,
and no HDF5 dependency: [#454](https://github.com/vig-os/tessera/issues/454) owns vendor-feature isolation.
A feature-off request returns an actionable unsupported-format error before output creation. CI checks reduced,
full and SQL-enabled configurations; no feature may select another pcodec encoder configuration.

### 6. Consumer analysis schemas are guidance, not part of this decision

Consumers embed versioned schemas such as `dogplet:slide-features` with their own cell identifiers, tables and
analysis arrays. Use pinned `derived_from` to the `wsi`, producer identity, and generation config for code revision,
model weights digest and parameters. Reference the slide coordinate frame for observations. Do not add built-ins
for each consumer output or encode a consumer ontology in the WSI importer.

Do not prescribe polygon storage here: [#580](https://github.com/vig-os/tessera/issues/580) owns geometry primitives;
ADR-0056 §3 rejects variable list columns today. [#768](https://github.com/vig-os/tessera/issues/768) owns wide
row-aligned embedding vector columns; a separate array is possible consumer guidance, not an equivalent native
vector-column solution. [#950](https://github.com/vig-os/tessera/issues/950) owns nullable Python table writes;
missing values must not become sentinel measurements. Python schema embedding remains
[#567](https://github.com/vig-os/tessera/issues/567). None of these gaps is designed or represented as solved here.

## Alternatives and consequences

| Alternative | Decision and reason |
| --- | --- |
| Only generic `array`, or a consumer-only slide schema | Rejected: owner requires a stable Tessera slide contract |
| Built-ins for cells, polygons and model outputs | Rejected: analysis evolves independently |
| Rebuild all levels from level 0 | Rejected: changes pathologist pixels, filters, sample alignment and geometry |
| Derive imported transforms with `2^k` | Rejected: non-power-of-two scales and source translations are legitimate |
| Copy source Zarr payloads unchanged | Rejected: bypasses canonical encoding and codec isolation |
| Decode vendor JPEG in Tessera | Rejected: ADR-0056 H2; preserve raw as blob and pin the external conversion |
| Replace `.tsra` with an OME-Zarr container | Rejected: loses the sealed heterogeneous product boundary (#287) |
| Add HDF5/Arrow or a per-format crate | Rejected: unnecessary for the array waist and contrary to ADR-0057 topology |

Costs: a new built-in contract, explicit planar geometry, more source codecs in the ingest feature, per-level
metadata, and a stronger attestation requirement. Benefits: exact source-level pixels, inspectable physical units,
provenance back to the vendor record, bounded ingestion and independently versioned consumer analyses.
This ADR does not change accepted ADR statuses or claim those costs have been implemented.

## Scope and follow-up ownership

General N-D `[t,c,z,y,x]`, additional sample formats, extra codecs, remote stores and sharding remain #1054
follow-ups; no silent flattening of real z/time. Direct TIFF ingestion remains #394; directory-shaped acquisitions
remain #393. NGFF export/store-facade symmetry is [#583](https://github.com/vig-os/tessera/issues/583), aligned with
Issue #287. Existing NGFF 0.4 export is not evidence that v3/0.5 input or planar colour export already works.

Label images, macro/thumbnail siblings and segmentation label pyramids are excluded from selection and output,
never treated as slide levels. They may contain burned-in identifiers; an explicit later opt-in and sensitivity
contract must be designed under #394/#1054. Do not add an opt-in that bypasses that missing contract.
Geometry/vector/nullability follow-ups are #580/#768/#950 as above. No issues are filed by this design PR.

## Ordered implementation sub-issues for the architect

After acceptance, file these under #1054 in this order. Each has a hard ceiling of **400 changed source,
test and documentation lines**; split further before implementation if the ceiling cannot hold. Fixture binaries
are generated from small checked-in recipes. These are proposed sub-issues, not existing issue numbers.

| Order | Sub-issue (line budget) | Acceptance proof required in that change |
| --- | --- | --- |
| 1 | Explicit planar spatial binding (350) | `[y,x,c]` world coordinates independent of c; reject bad bindings/units |
| 2 | Imported-level geometry resolver (350) | Anisotropic 3×/7× factors and independent translations survive reads |
| 3 | Built-in `wsi` schema and validation (400) | Blocks, models, channels, tiers, recipe, source checks |
| 4 | Feature gate and NGFF group/axis parser (350) | v3/0.5, squeeze, axis reorder, feature-off error |
| 5 | Lossless source codec adapter (400) | Sample bits, fills/edges, bad codec refusal |
| 6 | Per-lane decoder identity (300) | Derived triple covers codecs; overrides fail; unrelated lane triples stable |
| 7 | Conversion attestation and store inventory (350) | Missing parent/facts fail; store mutation fails |
| 8 | Bounded chunk staging into existing encoder (400) | Fixed chunks, exact u8, atomic publication |
| 9 | Multi-level ingest orchestration (350) | N levels → N arrays; no rebuild/sibling |
| 10 | CLI/spec integration and WSI cookbook (350) | Verb, inspect mpp/frame, error hints |
| 11 | Pyramid lifecycle integration (300) | Existing group reads, level-0 cascade and indexed-orphan hints (#956) |
| 12 | Reproducibility corpus and CI gates (400) | Cross-arch/feature/worker hashes, negative controls |

Steps 2 and 11 must preserve generated-volume behavior while routing imported WSI through actual level frames;
no compatibility layer or migration command is part of this work. Steps 8/9 include measured bounded-memory proof
on ksb before claiming whole-slide scale. No Rust build is required for this Proposed ADR itself.

## Verification contract

For implementation, each proof above must first fail against the pre-change behavior and then pass. In particular:

- Use a public vendor-derived fixture with a recorded conversion and source blob; assert one `wsi`, N array blocks,
  correct pinned source edge and the sealed decoder/conversion records.
- Compare every level's logical sample bytes, not just level 0 or aggregate stats. Include a fixture whose level 1
  deliberately differs from any Tessera fold of level 0, with odd edge sizes and transposed channels.
- Assert inspect exposes `um`, unequal x/y mpp and nonzero translation. Verify coordinates at corners and at each
  source level; channel index cannot change a point's position.
- Run x86_64/aarch64 lossless fixtures and feature/worker variants with declared nonzero fixture counts; assert
  content-hash equality. Pin expected recipe changes separately from content equality and reject a constant-hash
  implementation with changed-sample negative controls.
- Assert all refusal paths above, label exclusion, source/recipe validation and existing pyramid cascade semantics.
  Measure memory as slide size grows with fixed chunk concurrency; prove failure leaves no finalized product.

For this design-only change, review requirement coverage and local links, run Markdown/spelling and guardrails,
and require CI completion. These documentation checks do not establish the future ingest acceptance criteria.
