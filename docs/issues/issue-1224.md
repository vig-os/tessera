---
type: issue
state: open
created: 2026-12-31T08:47:33Z
updated: 2026-12-31T08:58:21Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1224
comments: 2
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2027-01-01T09:17:22.756Z
---

# [Issue 1224]: [docs(book): no guide for writing your own decoder in Rust; the parallel SequencedTable writer can't be found from the docs](https://github.com/vig-os/tessera/issues/1224)

## Problem

A Rust author who writes their own decoder (detector data, listmode, any format tessera doesn't ingest) can't find from the docs how to write a large table correctly and in parallel. The API is there and looks right for the job: `StreamWriter::open_sequenced_table_on` / `SequencedTable` (#812) takes numbered batches from many threads and seals the same bytes whatever the thread count. We found it only by reading `stream/sequenced.rs`, after building our decoder on something else.

Checked at `v0.1.0-alpha.9` (63c382b) and at `dev` 027d6b3:

| Where a decoder author looks | What they find |
|---|---|
| Book, every page and the README | `SequencedTable` / `open_sequenced_table_on`: no mention |
| "Ingesting your own data", "Ingest cookbook: writing your own data" | CLI and Python recipes; no Rust writer, no `StreamWriter`, no pointer to one |
| "Performance & the write engine" | One paragraph on `StreamWriter::push_table` (one input iterator); nothing on many producers |
| "Migrating a streamed table to `push_table`" | The best writer documentation in the book, but filed under Upgrading, so a new author has no reason to open it |
| `tessera-io` crate docs, first paragraph | "The streaming write engine (P3 / S17) lands here later", although it is there |
| `table::encode_streaming_to` rustdoc | Presented as the bounded-memory, larger-than-RAM path. It doesn't say that one table block holds at most `BLOCK_ROWS` (2^22) rows, nor point to `push_table` or `SequencedTable` |

## What happened to us

We picked `encode_streaming_to` plus `pack_streaming_verified` because its rustdoc describes exactly our case. That path encodes one block on one runtime and has no row check that we could find, unlike the deprecated `table_job_streaming`, which refuses with `NeedsPartition`. Our test data had fewer than 2^22 rows, so nothing pointed at the partition rule until we read the constant's own docs.

## Proposal

1. A book chapter, "Writing your own decoder (Rust)", under *Working with data*, with tested code. Suggested search words in the text: decoder, custom format, parallel, multi-threaded, larger than RAM.
2. A short choice table in it: small table → `table::encode`; one producer, any size → `push_table` / `open_table`; many producers → `open_sequenced_table_on` (dense batch numbers, the claiming rule, `window`, `max_in_flight_bytes`, what poisons the writer); calling `encode_streaming_to` directly → only for a single block of at most `BLOCK_ROWS` rows.
3. Links to it from the two ingest pages, the performance page and the crate docs; fix the "lands here later" sentence.
4. In the rustdoc of `encode_streaming_to` and `encode_streaming`: state the `BLOCK_ROWS` limit and link the partitioned writers.
5. For you to decide: should `encode_streaming_to` or the pack step refuse a table block above `BLOCK_ROWS`, as `table_job_streaming` does?

Related: #812 (the API), #817 (the C/C++ chapter; this is the Rust counterpart), #1217 (how agents learn tessera), #681 (encoder memory for one huge block).

---

# [Comment #1]() by [gerchowl]()

_Posted on December 31, 2026 at 08:49 AM_

A design question behind this, from the consumer side: **should a consumer have to choose a writer at all?** Ideally we hand tessera the data and it does the right thing.

We think the block rule itself is right. A fixed `BLOCK_ROWS` keeps the bytes and `content_hash` independent of threads and machine, and small blocks are what make pruning, parallel reads and bounded memory work. What didn't work for us is that the rule is the caller's job: a public function described as the larger-than-RAM path writes one block and doesn't mention or check it.

What we would like:

1. **One recommended entry point** for tables of any size: columns plus batches in, from one iterator or from many threads with batch numbers. Row grouping, leaves, encode workers and backpressure stay inside. `push_table` and `open_sequenced_table_on` are already close to this, and a table of at most `BLOCK_ROWS` rows stays one block, so it may only need a common front and clear naming.
2. **Adaptive scheduling, fixed layout.** Workers, queue depth and staging can adapt to the host and the data. Anything that changes the sealed bytes stays fixed, or is an explicit choice recorded in the manifest.
3. **Low-level functions marked as such**, and refusing what the format doesn't allow, with an error that names the right writer.
4. **Any batch size accepted**, including uneven and empty batches, since a decoder's natural unit rarely matches a row group.

One thing has to stay with the consumer: the row order, given as batch numbers when several threads produce the data. Tessera can't infer it.


---

# [Comment #2]() by [gerchowl]()

_Posted on December 31, 2026 at 08:58 AM_

A correction, and what happened when we tested it.

**Correction:** SPEC §5b is clearer than this issue suggests. Streaming writers must partition above `BLOCK_ROWS`, but a low-level constructor may write one block of any row count from data already in memory, and readers must accept it. So an oversized single block isn't forbidden in general, and refusing it everywhere (point 5 of the issue, point 3 of my comment) would break that rule. The narrower question is whether `encode_streaming_to`, a streaming function, should refuse it or at least warn about it.

**Confirmed on real data:** our decoder, built on `encode_streaming_to` and `pack_streaming_verified`, sealed tables of 35.6 M and 188 M rows as single blocks. Everything returned success, and verification passed. Peak RSS was 502 MiB and 2 260 MiB for 397 MB and 2.10 GB of output, about 1.1 to 1.3 times the encoded size for the whole process. The rustdoc's figure of 0.4 counts only the encoder's anonymous memory (#681), so the two aren't directly comparable, but a consumer who reads "bounded-memory" would not expect either. We are moving to the partitioned writer.


