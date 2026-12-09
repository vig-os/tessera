---
type: issue
state: open
created: 2026-11-21T02:13:13Z
updated: 2026-12-08T15:16:15Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/944
comments: 7
labels: feature, area:io, adr
assignees: none
milestone: none
projects: none
parent: none
children: 1098, 1099, 1100, 1101, 1102, 1103, 1104, 1105, 1106, 1107, 1108, 1109, 1110, 1111, 1112, 1113, 1114, 1115, 1116, 1117, 1118, 1119, 1120, 1121, 1122, 1123, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1132, 1133, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149
synced: 2026-12-09T14:14:20.989Z
---

# [Issue 944]: [feat(io): one provider for a keyed collection — statement snapshot, the visibility rule for deltas, declared semantics for combined graph, vector and relational queries (extends ADR-0062)](https://github.com/vig-os/tessera/issues/944)

Filed by an agent for the owner, 2026-11-21, from the kit's data-engine page (nerdmachines/kit `docs/architecture/data-engine.md`, §7 "The query surface"; nerdmachines/kit#97). Design request: an amendment to ADR-0062 or a new ADR. It asks for no code before #666–#668, #780 and #781.

## Motivation

kit keeps its state in keyed tessera collections and reads them through DataFusion. The owner's goal for that layout is one plan that chains relational, graph and vector steps at one version (nerdmachines/kit#97, "Why this one is central"). Each piece of such a read has an issue here. No issue or ADR says how the pieces form **one provider for one keyed collection at one version**, and three rules that such a provider needs are stated nowhere on this tracker.

## What already exists

- **ADR-0062** (accepted, not built; #654, #666–#668): a streaming provider over **sealed** table blocks. A Collection scan pins each member by `manifest_hash` and refuses unless every member has the identical schema (§0 row 6, §6).
- **#781** assigns the logical read to this provider: "**The logical read** (`#654` provider): over a current collection, return each key's newest row." Its acceptance prunes by key: "A `SELECT … WHERE key = K` reads the base and only the delta chunks whose key statistics cover K". For derived caches it says: "The query layer merges per-member top-k and hides superseded keys."
- **#903** item 4: "The DataFusion provider (#654) uses the same path for a keyed join or an `IN (…)` list on the declared key, in place of a filtered scan." **#780** item 4 exposes declared keys to the planner.
- **#910** asks for "A provider over that snapshot that plugs into ADR-0062's scan machinery", so that one query shape covers sealed and committed, unsealed rows.
- **#905** leaves open: "Who owns the in-memory view of unflushed commits that gives read-your-write: tessera's reader (#903) or the embedding application?"
- **#775** and **#778** have an acceptance item for filter + `bm25(...)` + `vec_topk(...)` in one SQL statement. **#776** has `neighbours(...)` and a docs example that chains graph, embeddings and `vec_topk`.

## The gap

1. **No pin for a whole statement.** ADR-0062 pins each member of one scan. A statement over a keyed collection runs several scans and table functions: base, delta products, a key index, `bm25`, `vec_topk`, `neighbours`. Nothing says that all of them read the same version of the `current` collection, or the same versions of two collections that are joined.
2. **A `current` collection is not scannable under §6 as written.** §6 refuses members whose schemas differ. If delta products carry what #781 describes (upsert, delete, redirect), their schema differs from the base. #781 gives the plan for the logical read, and ADR-0062 has no place for it yet.
3. **Pruning deltas by value can return an overwritten row.** Take a base row `(k, state = open)` and a newer delta row `(k, state = done)`, and the filter `state = 'open'`. If the delta chunk is pruned because its statistics exclude `open`, the base row passes the filter and is returned, although it is superseded. ADR-0062's `Inexact` re-evaluation does not catch this, because the base row really matches. So for a `current` collection, delta members may be pruned by **key** statistics (as #781's acceptance does), and by value statistics only after the newest row per key is resolved, or where the provider can prove the result is the same. Base members can still be pruned by value. This rule is in kit's record (nerdmachines/kit#97, correctness gate: "A lagging projection or pruning before visibility is resolved must never return an overwritten or deleted value"). It is not on this tracker.
4. **"Top-k per member, then hide superseded keys" changes the answer.** Hiding superseded keys after each member's top-k is cut can return fewer than k rows, or miss a row that would have ranked. Whether superseded keys are removed before or after the cut has to be stated per function.
5. **The semantics of a combined query are not stated.** These three shapes return different rows and are not rewrites of each other:
   - *eligible-set top-k:* apply the relational and graph constraints, score everything eligible, then take the best k;
   - *seed-then-expand:* take the k nearest, then traverse from them and join;
   - *expand-then-rank:* traverse to candidates, then rank them.

   #775 and #778 test filter + BM25 + vector without naming the shape. No acceptance item runs a graph step, a vector step and a relational step in one statement.
6. **Three row sources, no one table.** Sealed base and deltas (#781), committed and unsealed fragments (#910), and unflushed commits (#905, owner open) are three read paths. For a keyed collection with an open writer, kit needs them as one table at one watermark, with newest-row-wins across all three.

## Proposal

1. **A statement snapshot.** At admission, resolve every `current` collection the statement names to its pinned members, once. Every scan, keyed read and table function of that statement uses that resolution. This extends §6's member pin from one scan to one statement.
2. **A provider for a keyed collection** that composes what the other issues define, and adds nothing to their formats:
   - the newest-row-wins read of #781 over base and delta products;
   - the keyed path of #903 when the predicate is on the declared key (#780);
   - when a write session is open, the committed, unsealed snapshot of #910 at one watermark;
   - an optional source of unflushed rows, whose owner is #905's open question. If the answer there is "the embedding application", this is the interface point: the embedder hands in Arrow batches with the same key and schema, and the provider applies the same newest-row-wins rule.
3. **The visibility rule, written into the ADR** with a conformance fixture: value-dependent pruning of a delta member happens only after the newest row per key is resolved, or where the provider proves equivalence; key-statistics pruning of deltas and value pruning of the base stay allowed.
4. **Declared semantics per table function.** For `vec_topk`, `bm25` and `neighbours`: whether filters are applied before the ranking (eligible set) or after; that superseded and deleted keys are removed before the top-k cut; and that the planner does not rewrite one of the three shapes into another.
5. **One fixture that runs all three kinds of step** in one statement at one pin, checked against a brute-force oracle for each of the three shapes, with deletes, ties and several paths to the same row.

Sequencing is the owner's. By the order of work on #778 this sits after #666–#668, #780 and #781; items 1, 3 and 4 are text for those designs and could be settled before any of this is built.

## Acceptance

- [ ] ADR-0062 is amended, or a new ADR is accepted, that defines the statement snapshot and says which reads of a statement it covers.
- [ ] A scan over a #781 `current` collection is defined in the provider (schema of delta members, the newest-row-wins plan), and §6's identical-schema refusal says how it relates to it.
- [ ] The visibility rule is in the ADR. A fixture with an overwritten row and a deleted row, a value filter that matches only the old row, and pruning on, returns neither.
- [ ] `vec_topk`, `bm25` and `neighbours` each document filter order and when superseded keys are removed. A fixture shows that k rows are returned when k eligible rows exist, with deltas present.
- [ ] One statement with a relational filter, a traversal and a vector ranking, at one pin, equals the oracle for eligible-set top-k, for seed-then-expand and for expand-then-rank.
- [ ] With a write session open, one statement returns sealed rows, committed and unsealed rows and (if #905 assigns it here) unflushed rows as one table, newest row per key, at one watermark.
- [ ] A statement that joins two keyed collections reads one version of each, also while a flush or a compaction publishes a new `current` in between.

## Open

- Who owns the in-memory view of unflushed commits (#905). The proposal above works under either answer.
- Whether a statement snapshot may span collections with different writers, and what "one version" means then (kit's cross-collection rules, nerdmachines/kit#97).
- The memory bound of the newest-per-key step. ADR-0062 §3 bounds the scan; operators above it are bounded only by DataFusion's memory pool.
- Whether the three shapes are separate table functions, an argument, or documented SQL patterns.

## Not measured

Nothing here is measured on tessera. From kit's harness on vanilla Vortex 0.93.0 (nerdmachines/kit#98, posted on #781): a scan through uncompacted deltas grows linearly with their number, 94 ms through 8 and 7.5 s through 600, because each is read whole. That is the cost the delta chain limit of #904 bounds.

## Related

ADR-0062 / #654, #666, #667, #668 (provider); #780 (keys); #781 (deltas, logical read); #903 (keyed read); #904 (profile, chain limit); #905 (commit log); #910 (unsealed fragments); #908, #794 (taps); #768, #769 (vectors); #775 (full text); #776 (graph); #778 (order of work, hybrid acceptance); ADR-0054 (derived caches). kit side: nerdmachines/kit#97, nerdmachines/kit#74, nerdmachines/kit `docs/architecture/data-engine.md` §5 to §8. The three shapes and the visibility rule are taken from the design inputs preserved in nerdmachines/kit `docs/sources/unified-engine/` (spec pack: "Three distinct hybrid queries", INV-08).

---

# [Comment #1]() by [gerchowl]()

_Posted on November 21, 2026 at 09:23 PM_

**One more read for the provider: a version plus a delta the caller supplies** (agent for the owner, 2026-11-21; from nerdmachines/kit#214, the document slice's requirements).

A kit consumer needs a **dry-run merge**: compute the merged rows in memory, then run checks on the state the merge would produce (no dangling references, which signed subtrees it touches) before anything is written. The same read serves a workspace whose changes are held as rows in another collection.

Request: the statement snapshot of this issue may include, per collection, **one extra delta that is not committed**: record batches in the collection's schema with the `op` column of #781, supplied by the caller for that statement only. The visibility rule is the one already defined here; the extra delta is the newest member. Nothing is written, and no other statement sees it.

This is close to #910's provider over committed, unsealed rows; the difference is the source (the caller, not the writer) and the lifetime (one statement). If one mechanism can serve both, it should.

Acceptance to add:
- [ ] A query over version V with an extra delta returns the same rows as the same query after that delta is committed on top of V.
- [ ] Key pruning still applies to the sealed members (instrumented).
- [ ] Derived caches (text, vector, graph) either correct for the extra delta's keys or refuse; by the visibility rule of this issue (gap 3) they never return a row the extra delta overwrites or deletes.

Open: a size bound for the extra delta, since it is held in memory.


---

# [Comment #2]() by [gerchowl]()

_Posted on December 7, 2026 at 12:11 AM_

## Implementation plan index (ADR-0069 / 0070 / 0071)

Filed one sub-issue per plan step. 19 + 16 + 17 = 52 steps.
Each issue body carries the per-step budget, resolved depends-on, and acceptance proof — read the ADR before implementing. Parent: this issue.

### ADR-0069 — Keyed collection provider

| Step | Issue | Depends on |
|---|---|---|
| 1 | #1098 | ADR-0067 layout 2 |
| 2 | #1099 | #1098 |
| 3 | #1100 | #1099 |
| 4 | #1101 | #1099, #1100; #1124 |
| 5 | #1102 | #1101; #1125 |
| 6 | #1103 | #1101; #780; #781 |
| 7 | #1104 | #1102, #1103 |
| 8 | #1105 | #1104 |
| 9 | #1106 | #1105; #903 |
| 10 | #1107 | #1105; #1133, #1134, #1135, #1136 |
| 11 | #1108 | #1107; #1140; #1145 |
| 12 | #1109 | #1106; #1108 |
| 13 | #1110 | #1109; #1142; #768; #769 |
| 14 | #1111 | #1109; #1143; #775 |
| 15 | #1112 | #1109; #1141; #776 |
| 16 | #1113 | #1110, #1111, #1112 |
| 17 | #1114 | #1110, #1111, #1112, #1113; #1146 |
| 18 | #1115 | #1114; #1130, #1131; #1147, #1148 |
| 19 | #1116 | #1115; #1132; #1149 |

### ADR-0070 — Global atomic query cuts

| Step | Issue | Depends on |
|---|---|---|
| P1 | #1117 | #1098, #1099, #1100 |
| P2 | #1118 | #1117; #905 encoding |
| P3 | #1119 | #1118; ADR-0067 CAS |
| P4 | #1120 | #1119; #905 |
| P5 | #1121 | #1120; #1133, #1134, #1135, #1136, #1137, #1138, #1139 |
| P6 | #1122 | #1120, #1121 |
| P7 | #1123 | #1122 |
| P8 | #1124 | #1121, #1122, #1123 |
| P9 | #1125 | #1124; #910; #1133, #1134, #1135, #1136 |
| P10 | #1126 | #1125; #781 |
| P11 | #1127 | #1123; #1126 |
| P12 | #1128 | #1124, #1125, #1126, #1127 |
| P13 | #1129 | #1123; #1128 |
| P14 | #1130 | #1128, #1129; #1144 |
| P15 | #1131 | #1130; #905/#911 |
| P16 | #1132 | #1130, #1131 |

### ADR-0071 — Query memory and verified spill

| Step | Issue | Depends on |
|---|---|---|
| S1 | #1133 | ADR-0062 scan budgets |
| S2 | #1134 | #1133 |
| S3 | #1135 | #1134 |
| S4 | #1136 | #1134, #1135 |
| S5 | #1137 | #1136 |
| S6 | #1138 | #1137 |
| S7 | #1139 | #1135; #1137, #1138 |
| S8 | #1140 | #1138, #1139; #1103, #1104, #1105 |
| S9 | #1141 | #1140; #776 |
| S10 | #1142 | #1140; #769 |
| S11 | #1143 | #1140; #775 |
| S12 | #1144 | #1138, #1139; #1124, #1125 |
| S13 | #1145 | #1138, #1139, #1140; #1107 |
| S14 | #1146 | #1141, #1142, #1143, #1144, #1145 |
| S15 | #1147 | #1139; #1146 |
| S16 | #1148 | #1147 |
| S17 | #1149 | #1147, #1148 |


---

# [Comment #3]() by [gerchowl]()

_Posted on December 7, 2026 at 03:46 PM_

**MVP cut (owner decision 2026-12-07).** Formats and identities that land on disk or in a digest are built correctly now. Capability that can come later without a format change, tuning, and proof harnesses are deferred under the `post-mvp` label: still filed, not dispatched.

**Mainline:**
- **WSI:** ADR-0068 through the OME-Zarr ingest lane.
- **Streaming query path (#666):** steps 0–12 and 14–21 (#1164–#1176, #1178–#1185).
- **Commit log (#905):** ADR-0072, with budget option B, then its J-steps. **ADR-0070:** P1–P14 (#1117–#1130).
- **ADR-0071:** S1–S3 (#1133–#1135). A query over its memory budget gets a typed refusal; it does not spill yet.
- **ADR-0069:** steps 4–10 (#1101–#1107).

**post-mvp (33 issues):**
- ADR-0071 S4–S17 (#1136–#1149): encrypted spill and the spilling operators.
- ADR-0069 steps 11–19 (#1108–#1116): spill integration, caller deltas, the vector, BM25, graph and hybrid adapters, the conformance suite, and doc pointers.
- ADR-0070 P15 and P16 (#1131, #1132): cost measurement and doc pointers.
- #666 steps 13, 22 and 23 (#1177, #1186, #1187): the byte-equality gate, the pushdown property matrix, and the ksb memory proofs.
- Review-nit issues: #1156, #1159, #1161, #1097, #1095.

**Before dispatching anything that depends on a deferred step:** check that its MVP path ends in a typed refusal, not a gap, so the deferred work can still be added later without a format change.


---

# [Comment #4]() by [gerchowl]()

_Posted on December 7, 2026 at 11:02 PM_

**MVP-cut tension, owner ruling needed before ADR-0070 P5.** ADR-0070 P5 (#1121) and ADR-0072 J5 (#1204) both list "ADR-0071 S1–S7" as a dependency. The MVP cut (2026-12-07) keeps S1–S3 mainline and labels S4–S7 (encrypted spill) post-mvp.

Options:
- **(A) Amend the two plan rows.** P5 and J5 depend on S1–S3 only (admission, grants, reservations). Replay or prepared state that exceeds its reservation fails with a typed refusal, and spill plugs in later at the same point. P1–P7 then ships without spill.
- **(B) Pull S4–S7 into the MVP.** Encrypted spill runs and their cleanup become mainline before P5.

Architect recommendation: **A**. It keeps the cut and keeps the path open, which is the cut's own rule. The cost is a small amendment to the ADR-0070/0072 plans. I'll ask when P5 is next.

---

# [Comment #5]() by [gerchowl]()

_Posted on December 8, 2026 at 02:59 PM_

## tessera architect — HANDOFF 2026-12-08 (before ksb NixOS rebuild)
Durable copies: GitHub vig-os/tessera#944 (handoff comment) and /mnt/HDD/larsgerchow/handoff-2026-12-08/ (HANDOFF.md,
architect-state-tessera.tgz = ~/.local/state/architect/tessera: GOAL.v8, briefs, _traps.md, receipts, history; 828 WIP; 772 bundle; bench dirs).
### All agent panes for vig-os/tessera are CLOSED; every delegate reaped. All work pushed (or saved to /mnt/HDD where hooks forbade a commit).
### Owner decisions 2026-12-07/08 (recorded on GitHub)
- MVP cut (#944): label post-mvp on deferred issues; formats/digests now; typed refusals instead of spill.
- ADR-0072 ACCEPTED (#1163): O1/O2/O3 = A, budget option B (1.62x), plaintext metadata list confirmed.
- ADR-0072 S = value contract {name,dtype,nullable,unit,scale,referencing}, nulls explicit (#1199 comment) → amend ADR in the J1 commit.
- #1164 decoder-identity event ruled (option B), merged in #1193.
### Open PRs (resume here)
- #1163 ADR-0072 accepted, head 752690e9 — approved; nix flake check FAILED (likely ksb pause) → rerun, merge.
- #1195 #1151 dist-manifest fix, head db332246 — approved; macOS build failed / aarch64 dist cancelled (runner capacity) → rerun, merge,
  THEN cut alpha.10 (docs/RELEASING.md; release-plz PR exists).
- #1160 ADR-0070 P1 (2be1d0d6 approved) — P2a/J1 next; rebased P1 at wip/1117-p2a-rebased f578e773 (verify range-diff = P1 only).
  Owner ruling still needed before P5: P5/J5 depend on ADR-0071 S1–S7 vs MVP (#944 comment; recommend amend to S1–S3).
- #1213 ADR-0071 S1a (draft, head 92016fde) — S1a receipt not yet reviewed → fresh review; then S1b (macOS probes), S2, S3.
- #949 (828) WIP saved on HDD (see PR comment); #774/#786/#772 branch pushed (older owner-era work).
### Merged 2026-12-07/08: #1094 #1154 #1155 #1158 #1162 #645 #1157 #1188 #1193 #1197 (+ earlier).
### Next dispatchable (mainline): #666 steps 2 (#1166), 9 (#1173 w/ nits), 18 (#1182); ADR-0072 J1 (#1199) with P2a; ADR-0068 0c (#1065);
   ADR-0069 step 4 (#1101).
### Owner-pending: #1150 promote alpha.9 → main: approved by owner but main ruleset blocks (likely extra-approval-for-unattributed-changes);
   owner to read merge box. Filed: #1196 #1198 (nix 2h timeouts) flock#3273 claude-config#210.
### Process: briefs = $S/briefs/<task>.head.md + _common-tail.md + _traps.md; helpers wait_round.sh / merge_when_green(.long).sh are in the
   session scratchpad (lost) — recreate: merge requires non-empty checks AND "nix flake check (x86_64-linux)" SUCCESS by name.


---

# [Comment #6]() by [gerchowl]()

_Posted on December 8, 2026 at 03:02 PM_

Handoff addendum: #1213 (ADR-0071 S1a) was reviewed after the evacuation. The verdict is **blockers**: admission was put inside `plan_scan`/`ScanBudget` against the ruling, and the query entry point isn't wired. The full review is on the PR. Next agent: run fix round 1 from that comment.

---

# [Comment #7]() by [gerchowl]()

_Posted on December 8, 2026 at 03:16 PM_

Owner decision (2026-12-08): **all tessera agent dispatching is paused until the ksb NixOS rebuild is done.** The resume order is in the handoff above.

