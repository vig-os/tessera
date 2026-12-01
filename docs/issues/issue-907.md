---
type: issue
state: open
created: 2026-11-18T20:57:34Z
updated: 2026-12-01T03:44:01Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/907
comments: 1
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:29.771Z
---

# [Issue 907]: [feat(io): timer flush for low-rate capture — bounded staging latency (ADR-0027, unbuilt)](https://github.com/vig-os/tessera/issues/907)

Context: the DAQ discussion for the kit's acquisition sessions (2026-11-18), following #203 and #794. ADR-0027 already designs this, and `accumulate.rs` names it as "later":

> A low-rate acquisition may **flush partial fragments on a timer** (bounded durability latency), not only when the buffer is full … The flush trigger is the *only* change (timer ∨ buffer-full); the mechanism is unchanged.

It isn't built, and no issue tracks it.

## Problem

Staging is triggered only by a full row group (`ROWS_PER_GROUP = 2¹⁶` rows). `OpenTable` and `TableStreamWriter` hold up to a row group of pending rows in RAM until then.

For a slow stream, that means hours with nothing durable. At 10 Hz, one row group fills in about **1.8 h**: a crash loses that window, and #794's commit tap stays silent the whole time. A writer should never sit on data indefinitely just because the rate is low.

## Proposal

- A **flush deadline** per table or lane: `max_staging_latency: Duration`. When it elapses, the pending partial group spills to a durable staging fragment, even though the group isn't full.
- This changes **staging only**. The sealed block still re-compacts to the fixed grid, so `content_hash` and `manifest_hash` don't depend on the timer, the push sizes or the rate (ADR-0026 and ADR-0027 invariant).
- Partial fragments are fsync'd and journalled like full ones, so `recover` keeps them.
- `StreamStats` reports timer flushes separately from full-group flushes.
- **Open:** whether a timer flush also emits a #794 event, with partial-group stats, or only an ingress-tap event (#908). It must never fold a partial group into the live MMR as if it were a final leaf.

## Acceptance

- [ ] A 10 Hz synthetic stream with `max_staging_latency = 1 s` has every row durable within 1 s plus the fsync time. Test: kill and `recover`.
- [ ] Property test: `content_hash` is identical with and without timer flushes, across push sizes, rates, worker counts and windows.
- [ ] No partial group ever enters the live MMR or chunk index as a final leaf.
- [ ] The timer adds no thread per table; one deadline wheel serves the writer.

Related: #203, #794, #795, #908, #909, ADR-0026, ADR-0027.

---

# [Comment #1]() by [gerchowl]()

_Posted on December 1, 2026 at 03:44 AM_

From kit ADR 0024 (one typed vector model at two scales, proposed): https://github.com/nerdmachines/kit/pull/510. Status: **pending**. These are incremental requests on top of this issue's existing scope; nothing here reopens it.

## For tessera#907 (writer control — pending)

- **Flush mechanics are tessera's; flush timing policy stays in the kit.**
  Per `data-engine.md` §8, tessera owns *how* a flush happens (sealing
  one delta product, advancing `sealed current`, truncating the log in
  that order); the kit owns *when*, under **OQ10**'s vetoable default
  (an idle-frame flush plus a 2 s hard upper bound). Shapes tessera#907
  may add (a tessera-driven write fence, an overlay-size trigger) are
  layered under the kit's timing policy, not replacing it.
- **A flush emits one sealed delta product per flush** (keyed on
  `feature_id`), carrying every row change committed since the last
  flush under one `(sealed_current_manifest_hash, commit_hash)`
  idempotency key; **`sealed current` advances before the log is
  truncated** (`data-engine.md` §5). The kit's bench times metrics and
  memory sampling at the flush boundary — a **proxy** reading sub-µs at
  1 M — not tessera's serialisation and sealing; the real mechanics cost
  is on this issue. Full compaction measures ~300–600 ms full-product at
  1 M in the sustained session (ADR 0024 § 3.1) and runs off the
  interactive path.




