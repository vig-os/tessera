---
type: issue
state: open
created: 2026-12-01T18:44:53Z
updated: 2026-12-01T18:44:53Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1087
comments: 0
labels: bug, area:core, area:imaging
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-02T23:51:07.515Z
---

# [Issue 1087]: [older readers silently ignore ArraySpec.spatial_axes; frame consumers don't honour the binding](https://github.com/vig-os/tessera/issues/1087)

Found reviewing PR #1085 (ADR-0068 step 1, #1066). Both of these must be fixed before the built-in `wsi` schema (step 3, #1068) ships interleaved-channel arrays.

1. Block specs are not checked for unknown fields (`tessera-core/src/manifest.rs:166`). A build that predates `spatial_axes` silently ignores the field and treats the channel axis `c` of a `[y,x,c]` array as a spatial distance, so it returns wrong world coordinates instead of refusing. Decide the refusal mechanism (for example `deny_unknown_fields` on block specs, or a required-capability marker in the manifest, see #844) and test it against a manifest carrying the field.
2. `warp_world` (`tessera-io/src/array.rs:1137`) and the NIfTI geometry path still read the frame using the trailing-axes default, not the binding. Route every frame consumer through `spatial_axis_indices`, or refuse arrays that carry a non-default binding, with a test for each consumer.

Refs: #1066
