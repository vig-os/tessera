---
type: issue
state: open
created: 2026-12-07T11:34:32Z
updated: 2026-12-07T15:46:04Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1186
comments: 0
labels: feature, post-mvp
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:44.934Z
---

# [Issue 1186]: [#666 step 22: Pushdown differential property matrix](https://github.com/vig-os/tessera/issues/1186)

query/io property fixtures: on/off comparisons for every supported dtype, NULL/boundary/all-NULL values and data forcing each current integer/string encoding; verify selected encodings. Proves #666 pushdown-safety acceptance across tier 1 and zones, boolean composition, narrowing and partial tail groups. ~350 lines; deps 21; ADR §§4,8 PR1. Compare unordered SQL results as multisets unless ORDER BY declares order.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
