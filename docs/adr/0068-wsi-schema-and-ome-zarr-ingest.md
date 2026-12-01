# ADR-0068 — Whole-slide images: built-in `wsi` schema and OME-Zarr v3 ingest

Status: **Accepted** (2026-12-01; deciders: the owner). Design only; no implementation claim.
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

Choose interleaved `[y,x,c]` for the Tessera WSI product because the binding owner chose that image contract and
RGB tile/ROI consumers read contiguous pixel triples without another interleave. This costs one bounded transpose
for channel-first sources. NGFF's `[c,y,x]` is a good source layout: its trailing spatial axes avoid that transpose
and agree with ADR-0030 §4's spatial-sub-axis intent. It would not remove the need for an explicit planar binding,
however: today's `WorldFrame` consumes three indices and the three-trailing-axis default still includes c for a
rank-three colour image. An explicit two-axis binding prevents channel-as-distance errors in either layout and
makes the consumer contract independent of source order. The cost is reader/validator work before shipping; the
choice does not assert that Tessera's interleaved layout is NGFF's native ordering.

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

Reconcile ADR-0030 §3 with the implementation for **every** pyramid: each level's `ArraySpec` stores its own
`world_frame` once. Generated levels already do this (`tessera-io/src/array.rs`, `downsample_max_3d`): the writer
computes them with `WorldFrame::at_level`, then stores them. The amendment concerns the origin of those frames,
not whether they are stored: generated frames follow the fold's geometry; imported frames come from source
transforms. Readers use the stored level frames in both cases. Derived downsample factors are
`d_y(k) = mpp_y(k)/mpp_y(0)` and similarly for x. For imported levels they need not equal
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

The proposed future surface is `tessera ingest array <STORE> --from ome-zarr --product wsi`; it does not exist today.
The current `ingest array` accepts only `--from npy|npz` and has no `--product` flag. Extend its parser and dispatch
explicitly, preserving the primitive verb axis. Add image-group selection when more than one image exists, a
verified source-product reference, and an upstream conversion attestation in the ingest spec. No `ingest wsi` or
vendor verb. CLI/spec integration and the cookbook are future implementation work, ordered in the plan below;
source/spec option spelling must reuse the existing ingest surface where available.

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

Under ADR-0056 §6a and ADR-0058, the chosen input reader is an **in-tree** Zarr v3/NGFF parser plus direct codec
adapters in `tessera-ingest::ome_zarr`, not the array writer's `zarrs` reader. Its recipe value is:

```json
{
  "name": "tessera/ome-zarr",
  "features": "blake3:<mechanically-derived-ome-zarr-lane-digest>",
  "backends": {"flate2": "zlib-rs"}
}
```

This is the existing in-tree `Decoder::NPZ` convention: `version_of = None`, `lane = Some("ome-zarr")`.
Do not invent a reader-library version or use Tessera's release number as one. The producer already records the
Tessera build/commit. The source codec configuration is separately sealed. The additional `backends` fact
**amends ADR-0056 §6a**: dependency pins remain mechanically derived, but the backend tag is a maintainer-declared
expectation checked against the workspace build matrix, not mechanically discovered inside flate2 at runtime.
For those checked builds it names the selected implementation for standalone gzip and Blosc zlib streams.
A dependency alias or a request for `miniz_oxide` does not establish that implementation. This distinction and
the external-build limit below are part of the recipe's contract, not a universal build-honesty claim.

**Digest coverage requires a mechanism change.** Today `decode_path::lane_roots` discovers only `dep:` entries;
it cannot discover the non-optional `flate2` already used by NIfTI, and it ignores `flate2/zlib-rs` forwarding.
Extend it to union discovered optional roots with **declared non-optional roots** per lane in package metadata,
for example `[package.metadata.tessera.decode-roots]` with
`ome-zarr = ["flate2", "serde_json", "zstd", "blusc"]`. These are actual Cargo dependency keys, not version
strings. Resolve workspace dependencies and renamed package keys to locked package identities before traversing
their dependency closures. Validate declarations against Cargo.toml, reject unresolved/ambiguous roots, and include
the closure of each root regardless of how it was enabled. These closures supply **candidates**, not automatic
digest membership: classification is per lane as decided below. Resolve duplicate versions by dependency edges,
never by bare crate name or by dropping a copy.

**Owner decision, 2026-12-01: per-lane classification.** Replace the global crate-name `IN_DIGEST`/`EXCLUDED`
lookup with lane-keyed declarations, for example `[package.metadata.tessera.decode-classification.ome-zarr]`
containing `executed = [...]` and `excluded = {crate = "reason", ...}`. `executed` names the dependency packages
whose code interprets that lane's source, including their decode-relevant transitive implementations; `excluded`
explains each candidate that the lane does not execute for decoding. Declarations use dependency-edge/package
selectors. All root, executed and excluded selector declarations are **version-free**: use dependency keys and
edge paths to distinguish copies, never literal versions. Resolve them to `(name, version, source)` only against
the build's lockfile. A dependency bump changes the resolved pin and digest, not the selector's validity; changed
or ambiguous dependency topology requires review. A shared helper may construct declarations, but no global
inclusion or exclusion silently applies to every lane.

Enumerate candidates from that lane's optional and declared non-optional roots using the locked closure, which
conservatively includes optional dependencies regardless of effective features. Every candidate must have exactly
one lane-local decision; unknown, conflicting or unresolved classifications fail the gate. Every executed selector
must resolve inside that lane's candidate set. Include only executed, decode-relevant identities in its pre-image;
classification is reviewed source knowledge, not an inference that every dependency in Cargo.lock runs.
OME-Zarr includes `serde_json` and the JSON parser implementation dependencies it executes, plus flate2, zlib-rs
and its other executed codecs. Arrow/Parquet explicitly exclude `serde_json`: their schemas use FlatBuffers/Thrift,
even when the lock closure reaches JSON through `arrow-schema`. The same package can therefore be included for
OME-Zarr and excluded for another lane without contradiction.

Land the replacement for existing lanes first. Translate their current global decisions into explicit per-lane
declarations while preserving each lane's existing selected package identities, sorted pre-image encoding and
`v2;` prefix byte-for-byte. Do not add OME-Zarr's backend tag to those pre-images. With input and producer/config
held fixed, every existing digest and corpus `manifest_hash` must stay identical; no corpus refresh is authorized.
Only then add the OME-Zarr classification and its backend tag. Roots, package resolution and classification data
are compiled into the `linked` library unit, keeping the current cache boundary rather than a stale build-script
string. This is an extension of the root mechanism and a replacement of global classification, not a new global
exception for JSON.

For OME-Zarr, declare derivation marker **`v3;`** because the backend tag changes pre-image composition
(`decode_path.rs::PREIMAGE_VERSION` rule). Its encoding is
`v3;pins=<existing sorted pin encoding>;backends={"flate2":"zlib-rs"}`, with the backend object in JCS form.
Step 6c replaces the single global `PREIMAGE_VERSION` constant, currently hard-coded by `lane_preimage_in`,
with a per-lane value used by that function. This is a lane-specific derivation version, not a global replacement
of `v2`: existing lanes retain their exact `v2;` bytes. Hash the OME-Zarr pre-image and emit the matching
`backends` value from its declaration. The lockfile does not reveal effective features. The future Gate B backend
check validates the tag for the workspace's checked configurations only; reject user overrides, and do not extend
that guarantee to arbitrary embedder builds.

Restore an **independent required-decoder assertion** from the codec **adapter registry**, separate from the
root/classification metadata. Every source-decoder dispatch entry must register a non-empty requirement descriptor
naming its root packages, executed transitive implementations and justified unused codec candidates; no default
empty descriptor or unregistered dispatch branch is allowed. Enforce this mechanically: codec dispatch must
use an exhaustive match over the registry enum, without a wildcard or a separate decoder dispatch path; every enum
variant supplies its requirement descriptor through the same exhaustive match. Adding a codec then requires its
registry variant and descriptor before it can be dispatched. The JSON/bytes reader is registered too. The gate
iterates the registry automatically, resolves these version-free package selectors, and asserts that each required
executed identity is reachable and included in the lane's digest. Thus omitting a package from both roots and
`executed` cannot hide it from the adapter's independent requirement. Descriptor contents remain reviewed source
knowledge; the gate prevents missing registrations and stale test lists, not an author falsely declaring what
code an adapter calls.

Generate version/source-bump controls for every registry-required root and executed transitive package, including
`serde_json`, `flate2`, `zlib-rs`, `zstd`, `zstd-safe`, `zstd-sys`, `blusc`, `zrip` and the Blosc-specific
`lz4_flex` copy. Each must change the OME-Zarr digest; only lanes excluding that package must remain unchanged.
Shared executed decoder bumps correctly affect every lane that uses them. `snap` is an explicit unused candidate while
Snappy input
is rejected: assert its lane-local exclusion and unchanged digest when bumped. If Snappy support is added, its
adapter must declare snap executed and automatically gain the changing-digest control. This respects the owner's
executed-only rule while testing snap's decision rather than silently forgetting it. Tests are generated from
registered descriptors, not another hand-maintained codec list. As a negative control, omit a required package
from both roots and `executed` while leaving the registry intact: required-decoder validation must fail even if
no metadata candidate reaches it. Also test rejection of an adapter with an empty requirement descriptor.

Negative controls must test membership rather than redundant reachability. In the real Blosc closure, removing
flate2 as a direct root would still reach it transitively and is not a useful control. Instead **omit flate2 from
the lane classification** while retaining Blosc: the still-reachable candidate must fail as unclassified. In a
separate standalone-gzip fixture with no Blosc root, remove the non-optional flate2 root while retaining its
executed declaration: validation must fail because an executed selector has no reachable candidate.

For lane-locality in prerequisite 0c, use a **synthetic OME-Zarr lane**, since the real feature does not exist yet.
Bump only `serde_json` in its synthetic lock resolution containing Arrow/Parquet's optional JSON edge: only the
synthetic lane's digest must change, while Arrow/Parquet pre-images, digests and fixed-input corpus seals remain
identical. Repeat this test against the real registered OME-Zarr lane in step 6c before recipe emission.
More generally, a crate executed only by lane A must move only A's digest when bumped; a constant
digest or a global JSON inclusion must fail. Also bump `flate2` and `zlib-rs` independently and require the
OME-Zarr digest to change. Test changed source identities as well as versions, and keep the untouched-lane
byte-equality assertion. These controls are prerequisites 0a–0c, before any OME-Zarr reader or codec integration;
steps 6b/6c then check the concrete lane/backend and emit its recipe.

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

Keep the reader in `tessera-ingest`: it shares canonicalization, spec dispatch, provenance and write sessions
with the other primitive ingest lanes, without inventing a second format crate or a parallel sealing path.
**#454 is an ordered prerequisite**, not a completed isolation guarantee. Today `hdf5-metno` and `hdf5-metno-sys`
are unconditional dependencies of that crate; choosing this module today therefore still pulls HDF5, even with
`default-features = false`. Until #454 lands, no HDF5-free WSI build or public `ome-zarr` lane is claimed. Require
its vendor-dependency gating and CLI bench dependency gating before enabling this lane; a reduced CLI/library
build must prove absence of HDF5 in its resolved dependency graph. Metadata/schema design work can proceed first.

Add the future additive `ome-zarr` feature and its CLI forwarding after that prerequisite. The CLI `full` feature
also does not exist yet; introducing it under ADR-0057/#454 and including `ome-zarr` in that future capability set
is implementation work, not today's build surface. Extend core only for schema/binding/validation mechanisms;
encoding and sealing remain in `tessera-io`. This lane introduces no Arrow dependency.

**Codec implementation choice.** Parse the supported Zarr metadata, chunk grid/keys, bytes/endian and transpose
stages in-tree, then feed direct decompression adapters. **Pin the effective flate2 backend to `zlib-rs`** for
all supported WSI builds. `cargo tree --locked --offline -e features -i flate2` in `tessera/` confirms the current
workspace resolves flate2 1.1.9 with `zlib-rs` enabled by Parquet's `flate2-zlib-rs` and ZIP's
`deflate-flate2-zlib-rs`, even though `rust_backend`/`miniz_oxide` are also enabled. Its `src/ffi/mod.rs` selects
C when `any_c_zlib` is enabled, otherwise zlib-rs when `zlib-rs` is enabled; miniz requires `not(any_zlib)`.
Thus gzip and Blosc's flate2 both use **zlib-rs**, not miniz, on that graph.

Make the future `ome-zarr` feature explicitly forward `flate2/zlib-rs` so a reduced build also selects zlib-rs;
this is legal for a non-optional dependency, unlike `dep:flate2`. Accept the shared flate2 package, but not an
unconstrained backend choice: Gate B must require `zlib-rs` present and `any_c_zlib` absent in every supported
WSI feature/target configuration. Miniz may remain compiled as a dependency; it is not the selected implementation.
A conflicting C-backend request fails the workspace gate before supported WSI authoring. Decode fixtures compare
reduced/default/SQL/future-full builds. This restriction is a workspace build policy, not a compile-time exclusion
or a claim that Cargo can make additive features mutually exclusive.

**Known enforceability limit:** an embedder or git/path dependency can enable `flate2/zlib`, selecting the C
backend ahead of zlib-rs, without running our workspace gate. That binary can still emit the declared
`flate2=zlib-rs` tag incorrectly. We do not claim a universal pin or fail-closed external authoring. This is the
same provenance-grade external-build gap tracked by [#989](https://github.com/vig-os/tessera/issues/989), which also
covers reading Tessera's lockfile instead of the consumer's resolution. Until that issue supplies trustworthy
external-build evidence, backend and version claims are warranted only for checked workspace builds. The sealed
tag is tamper-evident once written; it is not proof that an unchecked producer's claim is true.

Plain zstd uses the already locked `zstd` with no additional features. Blosc uses the decode APIs of the separate
[`blusc` 0.0.7](https://docs.rs/blusc/0.0.7/blusc/) dependency (exact implementation pin), including its
shuffle/bitshuffle handling and lz4/zlib/zstd/blosclz decode paths. Its published dependency graph uses `zrip` for
zstd rather than the writer's `zstd-sys`; its zlib path shares the flate2 backend constrained above. It also pulls
in `snap`, which is already in today's global `IN_DIGEST`; classify it per lane under the owner decision rather
than inheriting that global entry. Classify the codec packages the adapter executes for its accepted profiles;
explain unused candidates such as an unsupported compressor in that lane's exclusions. It does not enable
`zarrs` features. Pin its transitive decode closure in the lockfile and recipe. Reject unsupported codec/filter
combinations before decoding; never invoke these libraries' compression APIs in the writer.

Retain blusc for its Rust decoding implementation and avoidance of native Blosc codec linkage, with explicit
costs: `lz4_flex ~0.12` cannot unify with the locked 0.13.1, so both copies remain and the Blosc lane digest must
include its 0.12 copy. Its archive also declares a dead `pkg-config` build dependency despite having no build
script: this is a Rust decoder, not a dependency graph free of build tooling. Record and audit that dependency;
do not silently patch it out or describe the whole dependency closure as pure Rust. Its 0.0.x maturity and small
release history add maintenance and correctness risk; the exact pin limits accidental changes, not defects.
Require generated C-Blosc reference fixtures for every accepted compressor/shuffle profile, cross-arch equality,
malformed-input tests and bounded-output checks before accepting the adapter. If it fails those gates, block the
adapter and revisit the library decision; neither profile drops nor a native fallback are implicit. A custom
Blosc decoder is rejected because implementing and maintaining its framing/filters/codecs would expand this
project's correctness burden. Native bindings remain the rejected alternative explained below.

The shared writer `zarrs` stays at its current pin with only `pcodec` and `zstd` explicitly enabled. Do not enable
its gzip/blosc features, alias the same crate under another dependency name, or assume an alias avoids Cargo
feature unification. Direct adapters avoid that change while retaining bioformats2raw's lossless input stacks.
Native Blosc bindings are rejected here to avoid another C codec/linkage surface beside the writer's libzstd.

**Mechanical enforcement before enabling ingest:**

1. Extend Gate B using `scripts/feature-snapshots.sh`: keep its existing full inverse-graph snapshots, and add a
   normalized package-id/version/source plus effective-feature comparison over the entire encoder dependency
   closure. Compare identical reduced CLI builds with `ome-zarr` off/on, then SQL and future-full builds, for both
   supported architectures. The effective encode-path features and versions must be identical within each pair;
   new inverse edges alone can change the existing snapshot text and must be explained rather than hidden.
2. Include the codec dependencies and lane roots in the decode-path classification gate. The resolved closure
   must contain no new edge enabling `zarrs` gzip/blosc or changing `pco`, `zstd`, `zstd-safe`, `zstd-sys` or other
   encoder features. Add a negative control enabling `zarrs/gzip`: the comparison must fail even if goldens happen
   to stay equal. Regenerate reviewed inverse snapshots; never refresh away an effective-feature mismatch.
3. Extend the same gate with a decoder-backend check: derive flate2's selected backend using the pinned release's
   actual precedence from the resolved features, require zlib-rs, and compare that result with the recipe tag.
   Negative controls enable a C backend (which takes precedence) or remove zlib-rs in a reduced synthetic graph;
   both must fail the workspace build gate. This does not protect unchecked embedders (#989). Version changes
   require re-auditing flate2's precedence. Do not infer
   the selected backend from requested features or the mere presence of miniz in the lockfile.
4. Gate A compares existing array/table corpus payloads and content hashes, including pcodec and zstd writer
   cases, across off/on, SQL and future-full builds. Also compare new WSI fixtures across enabled configurations.
   Fixture counts must be nonzero. Any encoder-closure or content change blocks the adapter, not an excuse to
   regenerate writer goldens. A dependency that fails isolation needs a new design decision before it lands.

These graph checks are future gate extensions, not capabilities the current snapshot script already provides.
A feature-off request must return an actionable unsupported-format error before output creation. The codec
adapters, isolation gate and corpus proof land before CLI exposure; the plan splits their work explicitly.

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
| Channel-first `[c,y,x]` output | Rejected: RGB consumers need interleave; planar binding is needed either way |
| Shared `zarrs` with extra decoder features | Rejected: Cargo unification changes the encoder build |
| global classification, accept churn | Rejected: owner (2026-12-01) requires unchanged unrelated-lane seals |
| leave the parser unsealed | Rejected: owner (2026-12-01) requires JSON decoder identity for OME-Zarr |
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

The architect files these under #1054 in this order. Each has a hard ceiling of **400 changed source,
test and documentation lines**; split further before implementation if the ceiling cannot hold. Fixture binaries
are generated from small checked-in recipes. These are planned sub-issues, not existing issue numbers.

| Order | Sub-issue (line budget) | Depends on | Acceptance proof |
| --- | --- | --- | --- |
| 0 | #454 vendor-feature isolation (external) | None | Reduced CLI/library graphs omit HDF5 |
| 0a | Per-lane classification replacement (350) | None | Existing pre-images and corpus seals byte-identical |
| 0b | Declared-root/package resolution (350) | 0a | Non-optional/aliased roots; duplicate identities resolved |
| 0c | Lane-local digest controls (400) | 0b | Synthetic OME lane JSON bump; missing classifications fail |
| 1 | Planar spatial binding (350) | None | Channel-independent world coordinates; bad bindings refused |
| 2 | Stored-level geometry resolver (350) | 1 | Generated/imported frames; anisotropic 3×/7× transforms |
| 3 | Built-in `wsi` schema (400) | 1, 2 | Blocks, samples, tiers, source and recipe constraints |
| 4a | Future feature graph/CLI forwarding (250) | 0, 0c | Introduce/extend future `full`; feature-off error |
| 4b | NGFF group/axis parser (350) | 4a | v3/0.5 selection, singleton squeeze, channel permutation |
| 5a | Bytes/endian/transpose adapter (350) | 4b | Source bits, bounds, fills and edge chunks |
| 5b | Direct gzip/zstd adapters (350) | 5a | Reference pixels, corrupt/truncated chunks refused |
| 5c | Blosc adapter (400) | 5a | Reference profiles, shuffle/bitshuffle, limits and bad headers |
| 5d | Encoder feature-isolation gate (400) | 5b, 5c | Paired encoder closures equal; gzip negative control fails |
| 6a | Required-decoder adapter registry (350) | 0c, 5d | Exhaustive enum dispatch; required descriptors |
| 6b | Concrete lane/backend gates (400) | 6a | Exhaustive dispatch coverage; bump and backend controls |
| 6c | Per-lane recipe emission (350) | 6b | Per-lane version value; real JSON isolation; v3/v2 |
| 7 | Conversion attestation/inventory (350) | 3, 6c | Missing parent/facts and store mutation fail |
| 8 | Bounded staging to encoder (400) | 5d | Fixed chunks, exact u8, atomic publication |
| 9 | Multi-level orchestration (350) | 2, 3, 7, 8 | N levels → N arrays; no rebuild/siblings |
| 10 | Pyramid lifecycle integration (300) | 2, 9 | Group reads, level-0 cascade and orphan hints (#956) |
| 11 | Corpus and CI integration (400) | 6c, 9, 10 | Cross-arch/feature/worker hashes and negative controls |
| 12 | Primitive CLI/spec extension (350) | 4a, 9, 11 | Add `--from ome-zarr`, `--product` and source/spec inputs |
| 13 | Inspect and WSI cookbook (300) | 10, 12 | mpp/frames, future command examples, actionable errors |

Step 0 is the existing external #454 prerequisite, not a new issue or a claim that all of #454 fits 400 lines;
its implementation must be split into <=400-line changes before it is scheduled. The numbered new sub-issues
above are each bounded independently, including their tests and docs. Steps 0a–0c land before the OME-Zarr
feature, parser and codec steps, independently of the external #454 work. Dependencies control execution order:
step 11 intentionally gates public CLI exposure in 12, so a feature can be tested through the library first.
Steps 2 and 10 preserve generated-volume behavior while using stored frames for every pyramid. Steps 8/9 include
measured bounded-memory proof on ksb before claiming whole-slide scale. No compatibility layer, migration command
or Rust build is part of this design-only acceptance change.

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
