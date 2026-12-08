---
type: issue
state: open
created: 2026-12-07T11:34:07Z
updated: 2026-12-07T11:34:07Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1170
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:53.337Z
---

# [Issue 1170]: [#666 step 6: Typed fill worker pool with a live verifier consumer](https://github.com/vig-os/tessera/issues/1170)

container.rs verification/scan/fill.rs: replace verify_payloads_multithread's worker plumbing with typed block-fill jobs, fixed workers and completion cells. Proves same legacy results/error wrapping, eager thread creation, failed jobs resolve cells and all workers join. ~360 lines; deps 5; ADR §§3,7. Preserve existing verifier sizing/serial threshold; scan will supply P, not host cores.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
