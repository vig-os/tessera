---
type: issue
state: open
created: 2026-12-07T11:34:01Z
updated: 2026-12-07T11:34:01Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1166
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:55.358Z
---

# [Issue 1166]: [#666 step 2: Closed predicate representation and conservative evaluation](https://github.com/vig-os/tessera/issues/1166)

scan/predicate.rs plus planner integration; reuse Predicate/Literal/CmpOp in existing select_blocks_overlapping statistics checks; unknowns remain eligible. Proves comparison/IN/IS NULL/IS NOT NULL/AND/OR rules, i128 mixed integer boundaries and all-NULL groups. ~340 lines; deps 1; ADR §4. No unsupported NOT, float, cast or string statistics pruning is inferred.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
