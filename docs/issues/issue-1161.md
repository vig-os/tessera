---
type: issue
state: open
created: 2026-12-07T10:11:34Z
updated: 2026-12-07T10:31:16Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1161
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-07T10:58:39.388Z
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

