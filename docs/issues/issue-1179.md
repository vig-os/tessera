---
type: issue
state: open
created: 2026-12-07T11:34:21Z
updated: 2026-12-07T11:34:21Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1179
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:48.598Z
---

# [Issue 1179]: [#666 step 15: DataFusion physical scan](https://github.com/vig-os/tessera/issues/1179)

New tessera-query crate, Cargo/flake/release metadata and DataFusion re-export; final documented ScanExec constructor/ExecutionPlan is a runnable physical-plan consumer of capped TableScans. Proves partition/batch/error/drop behavior via execute_stream; ~350 lines; deps 10,11 + Arrow gate; ADR §§1–3; Gate B.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
