---
type: issue
state: open
created: 2026-12-07T11:34:13Z
updated: 2026-12-07T16:12:11Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1174
comments: 1
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:51.199Z
---

# [Issue 1174]: [#666 step 10: First complete local streaming execution](https://github.com/vig-os/tessera/issues/1174)

scan/execute.rs plus Arrow schema/conversion helper: TableScan/open connects plan, local source, P-worker fill pool, scan-local runtime and bounded producer channel. Includes explicit row ranges + RowCount split, declared Arrow target fields, batch slicing, limit and drop/join. ~390 lines; deps 1,3,4,7,8,9 + Arrow gate; ADR §§1,3,7; fitting projection/NULL/LIMIT and scanned corruption tests.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 04:12 PM_

Carry-over from the review of PR #1188 (#666 step 1): `ScanUnit::new` (`scan/plan.rs:28`) accepts any row range unchecked, and its docs say so. If this step executes caller-built units, it must check window alignment and block bounds there and refuse with a typed error, with a test.

