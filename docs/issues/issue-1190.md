---
type: issue
state: open
created: 2026-12-07T15:21:21Z
updated: 2026-12-07T15:21:21Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1190
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:43.430Z
---

# [Issue 1190]: [feat(ingest): blob-series keeps relative paths, refuses colliding names and streams (directory-tree data releases)](https://github.com/vig-os/tessera/issues/1190)

### Motivation
Data releases are directory trees: the vig-os/devkit#1754 data lane and its motivating repos, exoma-ch/nucl-parquet (Parquet tree, ~1 GB) and morepet/mat-vis (~28k files across ~3000 material directories). `blob-series` / `to_blob_multi_product` flattens a tree:

- Blocks are named `file_0000…file_NNNN` in input order.
- `BlobSpec.filename` keeps only the basename; a `source_label`'s `/` becomes `_` (`tessera-ingest/src/blob.rs`, `blob_filename`).
- Every file is read whole into RAM before packing. Only the single-file path streams.

Measured with alpha.9 on 20,000 files across 200 directories (the same 100 names in each): one `.tsra`, `verify` OK, but `distinct filenames 100, max dup ('tex_00.png', 200)`. The tree cannot be rebuilt, and #1754 §4's `members` op (relpath → digest) cannot be derived.

### Proposed
1. Record the **relative path** (POSIX, normalised, rejecting `..` and absolute paths) in the sealed descriptor, e.g. `BlobSpec.relpath`. Map it to an ADR-0063-legal block name deterministically, and add an `extract --all <dir>` that restores the tree.
2. Refuse case-insensitive collisions and reserved Windows names at ingest (cf. #690), with an error naming both paths.
3. Stream every blob in a series (bounded RAM).
4. Report when the output would exceed a configurable per-file ceiling (e.g. GitHub's 2 GiB per asset) so callers can shard into a collection.

### Acceptance
- [ ] A tree with duplicate basenames round-trips byte-identically via `extract --all`.
- [ ] Peak RSS for a 10k-file series is independent of total payload size.
- [ ] A conformance fixture with nested paths, pinned golden hashes.

Refs: vig-os/devkit#1754

