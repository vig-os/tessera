---
type: issue
state: open
created: 2026-12-07T11:34:11Z
updated: 2026-12-07T22:51:52Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1173
comments: 1
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:51.758Z
---

# [Issue 1173]: [#666 step 9: Reusable Vortex open/read/cache primitive](https://github.com/vig-os/tessera/issues/1173)

table.rs read helper consumed by existing blob decode paths; use open_read with a bounded source, layout-reader caching and a fresh segment cache per opened file. Proves existing dtype/null/selection decode equality, no cross-block SegmentId alias and unchanged corpus/digests. ~350 lines; deps 4,8; ADR §§1,3. Retain old public read behavior; only the new scanner imposes row windows.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 10:51 PM_

Carry-over from the review of PR #1197 (#666 step 8, head 0a01999a); fix these while changing `table.rs`:
- `table.rs:901-904`: `ReadSession` now drops session, then pool, then runtime; the old tuple dropped the runtime first. That is safer, but it is a behaviour change, and the commit and CHANGELOG don't mention it. Document it.
- `table.rs:3544-3550`: the "legacy oracle" calls the same `new_session`, so it isn't independent. Reword the comment, or build an independent oracle.
- `_workers` is read in tests at `table.rs:3590-3598` and `:4097`; rename it to `workers`.

