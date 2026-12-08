---
type: issue
state: open
created: 2026-12-07T11:34:29Z
updated: 2026-12-07T11:34:29Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1184
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:45.937Z
---

# [Issue 1184]: [#666 step 20: CLI streaming migration](https://github.com/vig-os/tessera/issues/1184)

sql.rs/main.rs/Cargo.toml: register provider, stream result batches to existing CSV/TSV writer instead of collect; sql feature points to query; explicit SealOnly flag and visible EXPLAIN/integrity policy. Proves current SQL tests/output/errors, logical leaf/legacy names, empty results and feature-disabled refusal unchanged. ~390 lines; deps 12,13,17,19; ADR §§1,3,7,8 PR1. Make eager modules test-only; oracle comparisons keep them live.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
