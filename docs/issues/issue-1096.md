---
type: issue
state: open
created: 2026-12-06T21:12:15Z
updated: 2026-12-07T00:40:20Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1096
comments: 1
labels: chore
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-07T10:59:10.654Z
---

# [Issue 1096]: [release: cut v0.1.0-alpha.9](https://github.com/vig-os/tessera/issues/1096)

Cut v0.1.0-alpha.9 from dev per docs/RELEASING.md (release PR #1051).

Why now: consumers benching tessera (dogplet-histo, visionx-rs) get:
- #454 / PR #1086: `cargo install tessera-cli` builds without HDF5 or DICOM by default (opt-in `dicom`, `hdf5`, `full`); release binaries still ship every decoder. This is a breaking change for source installs.
- #1053 / PR #1055: the aarch64-darwin Nix flake builds (HDF5_DIR fix), with a darwin CI workflow.
- ADR-0068 steps 1–2 (#1085, #1089): planar spatial binding (`ArraySpec.spatial_axes`, breaking for struct literals) and the stored-level geometry resolver.
- ADR-0068 accepted (WSI / OME-Zarr plan, #1054).

Acceptance: the tag is pushed and signed, the Release run succeeds, the notes contain only alpha.9's entries, the promotion PR is opened (the owner approves it), and the release is announced.
---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 12:40 AM_

Released: https://github.com/vig-os/tessera/releases/tag/v0.1.0-alpha.9 (Release run 47719646076 succeeded, pre-release, notes contain alpha.9 only, 12 assets). Promotion PR #1150 is waiting for owner approval. Regression found: `dist-manifest.json` is missing from the assets, tracked in #1151. Issue closes when #1150 merges.

