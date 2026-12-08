---
type: issue
state: closed
created: 2026-12-07T11:33:59Z
updated: 2026-12-07T22:26:41Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1165
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:55.930Z
---

# [Issue 1165]: [#666 step 1: Scan budgets and manifest planning](https://github.com/vig-os/tessera/issues/1165)

Add scan/{mod,plan}.rs, ScanBudget/ScanOptions/ScanUnit/ScanPlan, and LogicalTableView::plan_scan (reader argument if needed); planner is the first real budget consumer. Proves metadata-only planning, validated knobs, window multiples, ordered units, P=min(target,cap,units), empty input. ~330 lines; deps none; ADR §§1,3,6 partitioning,8 PR1. No execution or Arrow surface introduced yet.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
