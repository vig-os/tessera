---
type: issue
state: open
created: 2026-12-07T11:34:33Z
updated: 2026-12-07T15:46:06Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1187
comments: 0
labels: feature, post-mvp
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:44.449Z
---

# [Issue 1187]: [#666 step 23: Bounded-memory release gates](https://github.com/vig-os/tessera/issues/1187)

CI row high-water matrix plus ksb job/measurement harness and performance book; pinned budget/P/workers/window/channel, measured reader_state/idle baseline and separate hash/cache allocations. Proves §3 formula on a CI runner provisioned with more cores than budget; ksb eight exclusive cores, 1 GiB memory.max, swap off, ≥8 GiB decoded input, N/4N anon peaks <10% apart, oom_kill=0; eager oracle must OOM (oom_kill≥1). ~390 lines; deps 22; §§3,8.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
