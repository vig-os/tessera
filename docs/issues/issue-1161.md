---
type: issue
state: open
created: 2026-12-07T10:11:34Z
updated: 2026-12-07T15:46:11Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1161
comments: 1
labels: post-mvp
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:57.194Z
---

# [Issue 1161]: [refactor(ingest): finish declared-root resolution review nits](https://github.com/vig-os/tessera/issues/1161)

Follow-up to #1064 / #1158. The final compiled decoder and gate wiring is constrained to 400 changed lines; keep these review nits separate from that wiring:

- Move the ingest `semver` dependency to workspace dependencies and use `workspace = true`.
- Document that manifest git/registry/path source keys are not matched by declared-root resolution; multiple matching locked sources safely refuse.
- Document Cargo `VersionReq` prerelease matching (unmentioned prereleases do not match) and the distinct no-requirement behavior; add a prerelease regression test.
- Document the refusal of target-specific and build-dependency root keys, or explicitly support those tables.
- Rename or broaden `fallible_api_preserves_in_tree_absence_and_recipe_bytes` to match its assertions.
- Correct the changelog return type for `declared_lane_roots` to `Vec<(String, KeyedRoots)>`.
- Replace `Classification::Excluded(&'static str)` with a reviewed reason type while preserving existing pre-image and corpus bytes.

Acceptance: focused tests for behavior added or clarified, existing goldens unchanged, and no silent resolution fallback.

---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 03:22 PM_

More from the final review of PR #1162 (part 2c, head 4c6f606f):
- `tests/decode_path_gate.rs`: the stale and conflicting assertions in `lane_declarations_are_reachable_unique_and_have_exclusion_reasons`, and `decision.is_none()` in `every_decode_path_candidate_is_classified`, can no longer fire. Delete them, or rewrite them to test something.
- Untested refusal paths: `preimage_of` with an unknown lane; `lane_preimage` with no executed packages; `build_resolution`'s "missing exclusion reason" and "missing lane classification"; a refusal from `ingest_decode` (`feature_preimage`). The `info` test injects a made-up refusal instead of a real one.
- `classified()` (decode_path.rs:842) duplicates the `EXCLUSION_REASONS` lookup in `classification()` (:330). The name-only `classification()`/`closure()` are now used only by tests.
- Stale docs at `decode_path.rs:85-104` ("belong to step 0b"/#1064).
- CHANGELOG: mark the `resolve`/`closure`/`lane_preimage` changes **Breaking (Rust API)**, and move the workspace serde_json lock note out of the tessera-ingest CHANGELOG.

