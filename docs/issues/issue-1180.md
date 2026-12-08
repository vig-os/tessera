---
type: issue
state: open
created: 2026-12-07T11:34:22Z
updated: 2026-12-07T11:34:22Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1180
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:47.963Z
---

# [Issue 1180]: [#666 step 16: TableProvider and registration](https://github.com/vig-os/tessera/issues/1180)

query/provider.rs connects the physical scan to product registration; proves projection/aggregate/LIMIT parity versus test-only MemTable, exact unfiltered rows/inexact filtered statistics. ~310 lines; deps 15; ADR §§1–3,8 PR1. Until translation lands, all filters explicitly remain Unsupported/residual.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
