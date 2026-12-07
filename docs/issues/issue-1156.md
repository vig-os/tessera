---
type: issue
state: open
created: 2026-12-07T06:55:46Z
updated: 2026-12-07T09:32:38Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1156
comments: 1
labels: chore
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-07T10:58:40.486Z
---

# [Issue 1156]: [pyramid contract: definition checks and refusal-reason follow-ups from #1094](https://github.com/vig-os/tessera/issues/1156)

Follow-ups from the final review of PR #1094 (ADR-0068 step 3 part 1, head 390d3d9f). None blocked the merge.

**`check_definition` misses contracts that can never be satisfied** (`tessera-core` `pyramid.rs`):
- `axes.len() != 3`: every manifest then fails at "shape rank".
- `spatial_axes` naming axes that aren't in `axes`.
- Fixed `names` with duplicates or blanks: every manifest then fails the distinct-names check.
- `channels: Some(0)`: refused with the confusing "conflict with fixed names []", and untested.

**Refusal reasons that don't name the offending value** (`pyramid.rs` `check`):
- "unsupported or missing sample model"
- "ordered channel names are required"
- "only canonical numbered image blocks are allowed"
- "invalid array spec" (also lacks the level)
- "world_frame is required" (also lacks the level)

**Reasons that cover several rules:**
- "image levels must be unique arrays" covers two rules, and the non-array case is untested.
- Five source-edge conditions share one reason that doesn't say which condition failed.

**Consider:** a typed reason enum inside `Error::PyramidContract` instead of strings, so tests match the rule rather than its text.

**Formatting:** `error.rs` has no blank line between the `PyramidContract` and `LevelGeometry` variants.

---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 09:32 AM_

More from the final review of PR #1157 (wsi schema, head a3360e9c):
- The last line of the SPEC.md wsi section, "deliberate new `wsi` digest golden", is process detail; it belongs only in `column_contract.rs`.
- `wsi_schema.rs` has no multi-level case where c changes between levels ("constant c", ADR-0068 L39/L112). Check whether part 1's generic tests cover it; if not, add one.
- `wsi_schema.rs`: the `slide()` generation JSON is one very long line, and items have no blank lines between them.

