---
type: issue
state: open
created: 2026-12-07T11:34:02Z
updated: 2026-12-07T11:34:02Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1167
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:54.914Z
---

# [Issue 1167]: [#666 step 3: Verified tier-1 index planning](https://github.com/vig-os/tessera/issues/1167)

scan/plan.rs, multiblock.rs/chunk_index.rs shared trust helpers; actual planner reads only digested .cidx, validates role/target/group counts/checked aggregate and per-group counts. Proves N−k pruned groups, block exclusion, missing/untrusted index disables pruning without decoding a data column. ~330 lines; deps 2; ADR §§4,7,8 PR1; honor indexed-digest/masked fields if present at implementation time.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
