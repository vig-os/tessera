---
type: issue
state: closed
created: 2026-12-07T11:34:10Z
updated: 2026-12-07T23:52:07Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1172
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:52.307Z
---

# [Issue 1172]: [#666 step 8: Reusable scan-local Vortex session setup](https://github.com/vig-os/tessera/issues/1172)

table.rs session helpers used immediately by existing READ_RT creation; factor explicit runtime/worker ownership while preserving existing defaults and edition/encoding registration. Proves short-lived runtime isolation, old decode equivalence and caller-selected worker count without a global pool. ~250 lines; deps none; ADR §§1,3. New scanner must not inherit READ_RT or host-scaled materialise fan-out.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
