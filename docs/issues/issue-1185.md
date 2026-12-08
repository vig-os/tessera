---
type: issue
state: open
created: 2026-12-07T11:34:30Z
updated: 2026-12-07T11:34:30Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1185
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:45.431Z
---

# [Issue 1185]: [#666 step 21: Full SQL equality and integrity corpus](https://github.com/vig-os/tessera/issues/1185)

query tests + CLI tests/docs for single/multiple events_NNNN blocks, projections, every closed-class operator, NULLs, aggregates, LIMIT, unsupported float filters and logical leaves. Proves MemTable equality; scanned flipped payload errors before that block's rows; tier-1-pruned flip is untouched. ~350 lines; deps 20; ADR §§4,7,8 PR1. Document unspooled second-pass concurrent-writer caveat and SealOnly limits.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
