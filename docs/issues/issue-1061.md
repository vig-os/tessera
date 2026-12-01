---
type: issue
state: open
created: 2026-11-30T23:54:04Z
updated: 2026-12-01T03:43:57Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1061
comments: 3
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:24.197Z
---

# [Issue 1061]: [feat(schema): vector geometry on the table substrate — polygons/lines/points at scale, bbox chunk stats, editable (kit #444/#451)](https://github.com/vig-os/tessera/issues/1061)

Kit data-engine request (index: #945). Consumer: nerdmachines/kit#444 (pathology workbench: millions of nuclei polygons per whole-slide image, editable, with per-cell features), and kit#451 (kit's vector document model).

## Ask
A **vector geometry convention on the table substrate** (Vortex), so polygons/lines/points at scale are first-class tessera data instead of an app-specific file format:

1. **Feature table**: `feature_id, label_id (→ #581's label registry), class/measurement columns (typed, schema-declared), bbox (min/max per axis), ring_count, vertex_count`, `derived_from`.
2. **Vertex encoding**: either a vertex table `(feature_id, ring, seq, x, y[, z])` or a `List<Struct{x,y}>` column per ring. Measure both (write size, scan by bbox, and edit-one-polygon cost) and pin one.
3. **Spatial pruning**: bbox in the chunk statistics (ADR-0059's monoids: min/max over bbox columns), so "features in this viewport/tile" prunes chunks like `count=0` does for arrays. Optionally a derived spatial index (an R-tree/quadtree aux cache, ADR-0054 style).
4. **Coordinates/units**: per-axis unit and reference frame via ADR-0032 (pixel ↔ µm), so a polygon layer aligns with its image pyramid.
5. **Edits**: a versioned edit model (one polygon changed ⇒ a new product `derived_from` the previous one plus an edit table), not a full rewrite; same question as the label-raster brush edits.
6. **Rasters stay arrays**: dense/block-sparse label masks stay Zarr v3 + pcodec with `count=0` pruning (ADR-0023/0031); scatter-sparse goes to COO tables (ADR-0031/0044, explicit producer selection). The geometry convention is for *vector* shapes (contours, ROIs, annotations), complementary to `roi`'s raster form (#581).

## Out of scope for tessera
Interchange formats (QuPath GeoJSON, SVG, DXF): app-slice adapters in kit/consumers, mapped onto this convention.

---

# [Comment #1]() by [gerchowl]()

_Posted on November 30, 2026 at 11:54 PM_

Addendum (owner question, 2026-12-01): **should pixel segments be stored as vectors (marching squares/cubes) instead of label rasters?** Add to the measurement in item 2:

- **Candidate encodings for an instance segmentation** (e.g. InstanSeg nuclei, ~10–20 px diameter, millions per slide):
  1. a label raster (uint32), Zarr v3 + pcodec, chunk-pruned;
  2. **integer-vertex polygons** on pixel corners (lossless against the mask), delta-coded ints in Vortex;
  3. **crack chain codes**: origin plus 2 bits per boundary step (exact, the most compact boundary form);
  4. marching-squares subpixel contours (lossy unless kept unsimplified; mainly for probability maps).
- **Metrics**: bytes per object; full-tile decode; "objects in viewport" scan; edit one object; overlap support. Note that rasters can't hold overlapping instances without channels.
- **3D**: marching-cubes meshes are expected to be *larger* than compressed voxel masks, and are treated as a derived render cache, not the stored truth. Confirm by measurement.
- **Data**: synthetic nuclei fields at realistic density, plus a bench script that dogplet-histo runs on its own slides (no slide data leaves it).

---

# [Comment #2]() by [gerchowl]()

_Posted on November 30, 2026 at 11:56 PM_

Context from kit: ADR 0020 (kit's typed vector scene: geometry grammar, instancing DAG, cost preflight, part identity, derivation key) is the document-scale half of the same model; kit#451 frames one vector model at two scales, and this issue is the data-scale storage half. Geometry grammar and units should agree with ADR 0020's.

---

# [Comment #3]() by [gerchowl]()

_Posted on December 1, 2026 at 03:43 AM_

From kit ADR 0024 (one typed vector model at two scales, proposed): https://github.com/nerdmachines/kit/pull/510. Status: **pending**. These are incremental requests on top of this issue's existing scope; nothing here reopens it.

## For tessera#1061 (vector storage: feature + vertex tables)

The kit references the existing tessera#1061 scope (feature + vertex
tables, vertex encoding, keyed read, delta products via tessera#781 which
this request does not reopen). The r3 incremental asks are:

### 1. A concrete spatial ordering or sealed spatial projection (pending)

The r2 bench showed the x5.9 chunk-pruning win depends on a spatially-
coherent row order (fable r1 blocker 5): with `feature_id`-shuffled rows,
`hybrid-p` falls to 14.63 ms viewport p50 (within noise of `hybrid`'s
14.52 ms, no pruning); spatial-sorted hybrid-p lands at **2.05 ms**
consistently (the r3 correction; the earlier 1.62 ms report was superseded
by `summary.md`'s re-measurement). The soa arms added in r3 confirm this
— both drop into the ~5 ms class under shuffled ids.

- **Request:** let a feature table declare a **spatial sort order**
  (`sort_by = hilbert(xmin, ymin)` or `sort_by = tile_order(scale, offset)`)
  that tessera applies at seal, so the chunk boundaries follow spatial
  locality. An alternative: a separately sealed **spatial projection**
  (one base, two chunking orders) with its own `.cidx`.
- **Why on tessera, not on the kit:** the chunk boundaries at seal are
  tessera's; the chunk statistics depend on them.

### 2. Deterministic conservative bbox quantisation on the chunk statistic (pending)

The kit's ADR 0024 § 2.1 declares the bbox chunk statistic with frame,
overflow and visibility rules; the tessera side needs these rules
deterministic so a cross-architecture seal is bit-exact.

- **Frame:** bounds stored at the integer image of the frame's
  `(scale, offset)` affine per ADR-0032 (never raw `f64`); a reader lowers
  to physical units through the affine at read time (ADR-0032 §7 store-
  don't-compute).
- **Rounding:** **outward-rounded** bounds (`floor(xmin)`, `floor(ymin)`,
  `ceil(xmax)`, `ceil(ymax)`) against the frame's integer grid.
- **Monoid:** merged by component-wise `min` / `max` (an exact monoid, so
  a cross-architecture seal is bit-exact; ADR-0059's lesson from
  tessera#472).
- **Overflow:** declare the quantisation range on the manifest; a feature
  whose bbox leaves the frame's integer grid refuses the write.
- **Newest-visible before pruning:** the bbox stat prunes only among rows
  whose newest visible version at the pinned manifest_hash can still match
  (`AGENTS.md`; `docs/architecture/data-engine.md` §5 INV-08).

### 3. Ring and polygon offsets on row-level upserts (pending)

The kit's § 1 data-scale subset carries ring offsets on `polygon` and
polygon offsets on `multipolygon`. For tessera's row-level edit
vocabulary (upsert + tombstone over tessera#781's delta products, keyed
on `feature_id`), include the ring and polygon offsets in the upsert row,
so a `polygon` or `multipolygon` upsert carries the ring layout.



## For tessera#1061 — LOD follow-up (pending, OQ8 / AC5)

A standalone LOD ask: **a sealed LOD pyramid per feature table**, with
level-per-chunk bbox and density statistics on each pyramid level, and a
simplified-ring vertex payload per level stamped `built_from`. The kit's
default is viewer-side density-binning (OQ8); the pyramid is the review
alternative, kept explicit as a kit-side ask so a slice whose zoom-out
viewport density-binning does not serve can veto the default.


Refs: kit#451, kit#444; this document is the kit's end of the comments,
not yet posted anywhere.


