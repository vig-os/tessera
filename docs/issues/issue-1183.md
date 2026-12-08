---
type: issue
state: open
created: 2026-12-07T11:34:27Z
updated: 2026-12-07T11:34:27Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1183
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:46.443Z
---

# [Issue 1183]: [#666 step 19: Extract the eager table builder](https://github.com/vig-os/tessera/issues/1183)

CLI sql/oracle.rs takes logical-view materialization/MemTable setup; run_with still calls it. Existing and focused single/multi-block SQL tests prove identical results. ~300 lines; deps 18; ADR §§1,8 PR1 oracle. Keep this internal, ready to become test-only at migration.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
