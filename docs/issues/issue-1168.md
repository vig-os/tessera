---
type: issue
state: open
created: 2026-12-07T11:34:04Z
updated: 2026-12-07T11:34:04Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1168
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:54.411Z
---

# [Issue 1168]: [#666 step 4: Checked local member ranges](https://github.com/vig-os/tessera/issues/1168)

container.rs/range.rs: share member validation with existing read_block/stream_block; add final local BlockSource byte-range operations over the retained file, checked offsets/lengths and positional I/O. Proves local-header/central-directory agreement, STORED enforcement, bounds/overflow/short-read refusal and byte counts. ~350 lines; deps 1; ADR §§1,6 local source,7. Preserve existing ZIP CRC, digest and error behavior on legacy APIs.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
