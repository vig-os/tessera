---
type: issue
state: open
created: 2026-12-07T11:34:16Z
updated: 2026-12-07T11:34:16Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1176
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:50.149Z
---

# [Issue 1176]: [#666 step 12: Local fill deadlock conformance](https://github.com/vig-os/tessera/issues/1176)

scan tests with deterministic gates: P=2, runs {1,2,3}/{3,4,5}, one-window blocks, first block fits channel, second exceeds it; drain partition 2 first while block 3 fill is held. Proves block 3 hashes once independently of blocked producer; corrupt variant wakes waiter with no block-3 rows. ~300 lines; deps 11; ADR §§3,7,8 PR1. Assert P threads before submission and after completion, including idle phase.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
