---
type: issue
state: open
created: 2026-12-07T11:34:26Z
updated: 2026-12-07T11:34:26Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1182
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:46.899Z
---

# [Issue 1182]: [#666 step 18: Extract eager Arrow conversion for the oracle](https://github.com/vig-os/tessera/issues/1182)

CLI sql/arrow.rs takes column_to_array/numpy_to_arrow; existing SQL remains its production consumer; add exact dtype/nullability regression tests. ~300 changed lines; deps none; ADR §§1,8 PR1 oracle. Move cost counts both sides; no output or dependency change.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
