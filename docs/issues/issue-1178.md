---
type: issue
state: open
created: 2026-12-07T11:34:19Z
updated: 2026-12-07T11:34:19Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1178
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:49.164Z
---

# [Issue 1178]: [#666 step 14: Engine-neutral Vortex filters](https://github.com/vig-os/tessera/issues/1178)

scan/predicate.rs/execute.rs: closed-class translation to bound Vortex expressions, exact literal narrowing, projection including predicate dependencies, no float/cast pushdown. Proves zone-prunable predicate reads fewer bytes than projection-only, projected rows and NULL/boundary correctness. ~350 lines; deps 2,10,11; ADR §4. Tier 1 keeps unknowns; unsupported filters stay with their caller.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
