---
type: issue
state: open
created: 2026-12-07T11:34:19Z
updated: 2026-12-26T09:09:38Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1178
comments: 1
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-27T08:10:27.791Z
---

# [Issue 1178]: [#666 step 14: Engine-neutral Vortex filters](https://github.com/vig-os/tessera/issues/1178)

scan/predicate.rs/execute.rs: closed-class translation to bound Vortex expressions, exact literal narrowing, projection including predicate dependencies, no float/cast pushdown. Proves zone-prunable predicate reads fewer bytes than projection-only, projected rows and NULL/boundary correctness. ~350 lines; deps 2,10,11; ADR §4. Tier 1 keeps unknowns; unsupported filters stay with their caller.

**Rules (all steps):** one PR of at most 400 changed lines, including tests, docs, lockfile and snapshots. Measure the real diff before coding further; if it grows past 400, split through an existing production consumer. No dead code suppressed with allow or expect, no product modules that only tests use, no placeholder APIs. Existing queries are unchanged until the CLI migration step. Each PR carries an Unreleased CHANGELOG entry, a test that fails before the change (shown once), real exit codes afterwards, and exhaustively classified errors. Dependency changes regenerate the Gate B snapshots in the same PR. All crate suites run through `scripts/ksb-test.sh`.

Parent: #666 (ADR-0062 PR1). Refs: #666
---

# [Comment #1]() by [gerchowl]()

_Posted on December 26, 2026 at 09:09 AM_

Evidence from petsys-rs (exo-pet/petsys-rs#60), at v0.1.0-alpha.9 on a real 1.47 M-hit table (9.1 MB block, 23 chunks):
- **The table API has no predicate,** only `decode_rows(row indices)`. `scan_chunks_at` never sets a filter, and `read_block` reads and blake3-hashes the whole block (`container.rs:1218-1244`). Each scan then copies it again (`table.rs:1692`, 2.9 ms per 9 MB).
- **1 % time window:** 6.3 ms through tessera, against 0.69 ms with a direct Vortex filter. The filter prunes to 1 of 23 chunks and reads 3.3 of 9.1 MB.
- **One chip:** 14.5 ms through tessera against 1.4 ms with the filter.

The zone maps exist and prune; the tessera API just doesn't reach them, so it is 9–10× slower on both queries. The same gap applies to #823.

