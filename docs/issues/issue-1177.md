---
type: issue
state: open
created: 2026-12-07T11:34:17Z
updated: 2026-12-07T15:46:01Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1177
comments: 0
labels: feature, post-mvp
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:49.644Z
---

# [Issue 1177]: [#666 step 13: Window byte-equality gate](https://github.com/vig-os/tessera/issues/1177)

io scan tests and performance-book fixture description; compare with one Vortex scan through the same counted source/cache, including long utf8 and dictionary-encoded columns. Proves equal physical bytes, identical rows, cache isolation, tail windows and no whole-blob/chunk collection. ~300 lines; deps 11; ADR §§3,8 PR1. Check actual encodings; do not silently substitute a fixed-width fixture.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
