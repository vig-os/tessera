---
type: issue
state: closed
created: 2026-12-07T11:33:57Z
updated: 2026-12-08T00:09:47Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1164
comments: 1
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:56.464Z
---

# [Issue 1164]: [#666 step 0: DataFusion 54→55 so the query boundary uses one Arrow major (59)](https://github.com/vig-os/tessera/issues/1164)

Prerequisite for every #666 step that crosses the query boundary. ADR-0062 §2 requires Vortex and DataFusion to use the same Arrow major at that boundary. On dev today, Vortex 0.93 uses Arrow 59 (arrow-array 59.3.2), the optional tessera-cli DataFusion 54 uses Arrow 58 (arrow-array 58.4.2), and ingest pins Arrow 58.4.2 through the workspace. DataFusion 55.x depends on arrow ^59.2.0. **Scope:** bump `datafusion` in tessera-cli from 54 to the latest 55.x, so the query path uses Arrow 59 on both sides. Adapt the existing `sql` module to the API changes. Regenerate the Gate B snapshots. **Out of scope:** ingest's Arrow 58 pin. It never reaches the query boundary, and moving it would be a decoder and corpus event under ADR-0068. Prove that no decoder digest or corpus golden changes, and that the `sql-tests` flake check passes. Document in the PR why two Arrow majors coexist and where the boundary is.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 04:36 PM_

Ruling (architect, applying ADR-0068 L204-212): with DataFusion 55, `chrono-tz`, `phf` and `phf_shared` leave the Arrow 58 locked closure. They were in the arrow and parquet decoder pre-images only because DataFusion 54 enabled `chrono-tz` in the `sql` build. The shipped build (`full,static-hdf5`) never compiled them, and the read path never executes timezone resolution (ADR-0056 H1, raw ticks). The ingest corpus is byte-identical with `chrono-tz` on and off.

This is a recorded decoder-identity event. The arrow and parquet decoder digests change, and so do seven corpus `manifest_hash` goldens (`ingest_parquet_*` ×6 and `ingest_arrow_ipc_scalars`). Every `id` and `content_hash` stays unchanged. Evidence: the round-5 investigation (shipped code path, ksb on/off corpus runs).

