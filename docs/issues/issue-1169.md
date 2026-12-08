---
type: issue
state: open
created: 2026-12-07T11:34:05Z
updated: 2026-12-07T11:34:05Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1169
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:53.850Z
---

# [Issue 1169]: [#666 step 5: Reusable bounded block hashing](https://github.com/vig-os/tessera/issues/1169)

Extract the 64 KiB hash loop from stream_block into a shared private primitive, consumed immediately by stream_block; retain its write-before-final-verification contract for existing callers. Proves digest identity, I/O error propagation and fixed ring allocation; no scanner may emit during this hash pass. ~230 lines; deps 4; ADR §§3,7. Raw range hashing later reports Error::Integrity rather than relying on ZIP CRC.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
