---
type: issue
state: open
created: 2026-12-07T11:34:08Z
updated: 2026-12-07T11:34:08Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1171
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:52.842Z
---

# [Issue 1171]: [#666 step 7: Verify-once cells and bounded fill ownership](https://github.com/vig-os/tessera/issues/1171)

scan/fill.rs used by the verifier from step 6; key jobs by product/block, share success/error and retain the result for the invocation, with queued jobs buffer-free. Proves duplicate concurrent requests hash once, failure wakes every waiter, cancellation/error joins and frees buffers. ~310 lines; deps 6; ADR §§3,7. Pool accepts fills only; no closure/pre-pass/general task entry point.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
