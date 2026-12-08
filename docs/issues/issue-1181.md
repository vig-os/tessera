---
type: issue
state: open
created: 2026-12-07T11:34:24Z
updated: 2026-12-07T11:34:24Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1181
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:47.475Z
---

# [Issue 1181]: [#666 step 17: DataFusion filter and metrics bridge](https://github.com/vig-os/tessera/issues/1181)

query/{predicate,metrics}.rs and provider integration: closed Expr class, always Inexact; EXPLAIN ANALYZE exposes counters/integrity. Proves residual FilterExec, casts/floats Unsupported, narrowing for all integer widths/bool/str and correct metrics. ~370 lines; deps 14,16; ADR §§2,4,7; no Vortex types/deps.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
