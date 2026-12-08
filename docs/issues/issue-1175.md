---
type: issue
state: open
created: 2026-12-07T11:34:14Z
updated: 2026-12-07T11:34:14Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1175
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:50.670Z
---

# [Issue 1175]: [#666 step 11: Window and prefetch accounting](https://github.com/vig-os/tessera/issues/1175)

scan/execute.rs/metrics.rs: bounded concurrent windows, current/next block ownership (at most two), derived segment-cache sizes, live rows and bytes/verification/emission counters. Proves configured window/channel/open-block caps, eager P fill workers and bounded buffering under a held consumer. ~360 lines; deps 10; ADR §§3,4 instrumentation,7. Step 10 must already obey caps; this adds overlap/observability.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
