# ADR-0069 — One provider for a keyed collection

Status: **Proposed** (2026-11-30). Design only for [#944](https://github.com/vig-os/tessera/issues/944),
including its caller-delta comment; [#945](https://github.com/vig-os/tessera/issues/945) indexes the kit's requests.
Extends [ADR-0062](0062-streaming-table-provider.md) §§3, 4 and 6. Uses
[ADR-0067](0067-collection-refs-version-edge-and-gc-through-members.md) for typed refs, collection versions,
member closure, pins and history. Does not accept either kit's proposed acquisition ADRs or this ADR by implication.

## Context and scope

A keyed collection must expose one logical table across sealed base and deltas (#781), committed unsealed
fragments (#910), and a declared source of unflushed commits (#905). Reading each independently permits mixed
versions, resurrected rows and incorrect top-k results. A caller also needs to query a version plus a private
extra delta before committing a merge. One statement may combine relational constraints, graph traversal and
ranking; their order changes the answer.

This ADR decides read composition, not a new storage format, writer protocol, branch mechanism or content merge.
The #781 design owns operation encoding, redirects, within-delta conflicts, base compatibility and compaction.
The provider consumes that validated contract; it must refuse an ambiguous order or unsupported operation.
Implementation waits for #666–#668, #780 and #781 as #944 requests. Green-field alpha correctness takes precedence
throughout: no compatibility adapters or migration verbs.

## D1 — A statement owns an immutable snapshot

Before physical planning or any data read, admission enumerates every tessera collection dependency, including
those inside joins, subqueries and table functions. It resolves each named `current` once, checks the typed
collection target and sealed member hashes, and creates an immutable statement context. Repeated references and
aliases reuse the same entry. Explicit version addresses stay explicit; two intentionally different versions of
one lineage are different entries. A function must declare dependencies at admission; a dynamically discovered
collection absent from the context is an error, never a late read of `current`.

Each entry records the collection `manifest_hash`, ordered base/delta member pins, logical schema and declared
key, writer/session identity if present, durable watermark W, the sealed coverage boundary, fragment handles,
and any admitted memory source. All scans, `get_many`, key joins, key `IN` lookups, `bm25`, `vec_topk` and
`neighbours` receive this context. None resolves a mutable ref during execution. Prepared statements acquire a
fresh context on each execution, never at preparation. An explicit version without a writer source reads sealed
members only; attaching a source requires its declared parent version to match that entry.

Admission uses repository read protection coordinated with ADR-0067's one writer lock: resolve and root all
selected versions before releasing protection. Use its durable pin mechanism for the version roots, with
collision-free internal names and explicit cleanup on normal completion, cancellation and error. A crashed query
can leave pins; stale-pin discovery and explicit removal must be documented, never guessed from elapsed time.
Pins protect recursive members against gc and #906 retention. Fragment and memory handles independently keep
their bytes alive through flush, seal and compaction, as #910 requires. Missing or wrong-kind members, failed
verification, or an unavailable requested watermark refuse the statement, never a smaller result.

For an open writer, acquiring an entry must atomically capture its published sealed version and its committed
suffix through W. Flush publication cannot create a gap or duplicate coverage: commits represented by a sealed
delta are excluded from the suffix by their writer commit positions. The handle preserves this mapping for its
lifetime; a later flush can publish another `current` without changing it. This is a #905/#910 integration
requirement, not permission to infer order from timestamps or read a mutable stage directory.

A two-collection statement always has one fixed entry per collection. Across writers the context records a
**vector of watermarks**, not a claimed global transaction. Within one repository, the selected sealed refs can
be captured under one lock; that alone does not synchronize independent writers' memory. Cross-writer atomic
admission remains an owner question below. Without an explicit coordinator token, requesting a globally atomic
cut is refused; ordinary per-collection consistency is named in the query contract.

## D2 — One logical schema and one visibility resolver

Keep ADR-0062 §6's identical-schema rule for ordinary multi-product unions. A declared #781 keyed collection is
a different registration mode, not an exception inferred from a column named `op`. Its base has logical schema S;
deltas have the validated #781 operation envelope over S. The provider checks key types, payload types,
nullability, base compatibility and operation validity before returning rows. It exposes S, not operation or
source bookkeeping columns. Delete payload absence must follow the operation contract, not fabricated SQL NULLs.
No implicit widening, column union or silent dropping of incompatible members is allowed.

The engine-neutral resolver belongs in `tessera-io`; `tessera-query` adapts it to DataFusion, preserving ADR-0062's
crate boundary. Source adapters supply immutable Arrow batches, declared source identity, coverage and precedence.
All paths use the same resolver, including scans and #903 key reads. #780 supplies the declared key; a key join
or key `IN` list uses #903's encoded lookup rather than a filtered full scan when that path is available.

Precedence is: base, sealed deltas in the validated collection member order, committed suffix in writer commit
order through W, the explicitly admitted unflushed source, then the caller's statement-only extra delta.
Collection order, not a writer-local `seq` or wall clock, orders reusable sealed deltas across lineages (#781's
fork comment). Within each source use #781's declared conflict order; refuse unresolved duplicate operations.
Unflushed coverage must identify which commits are already represented below it, preventing double application.
Do not include arbitrary ingress or partially acknowledged batches as committed rows.

Resolve the newest operation per key across all admitted sources. Keep every winning delete/redirect in the
shadow-key set. Anti-join base rows against that set; union surviving winning upserts; then evaluate predicates.
Redirects use #781's reference-resolution contract and never resurrect the old row as a second ranked entity.
Visibility determines both node rows and edge rows before graph traversal. This ADR does not introduce a second
redirect policy or traverse collection version-history edges as application graph edges.

Physical row counts summed across members are not exact logical row counts. Advertise absent or inexact
statistics until visibility has actually established them. Projection must retain keys and operation metadata
internally, even when SQL does not select them. Limits cannot truncate shadow discovery or winning-row resolution.

## D3 — Visibility precedes value pruning and ranking

A delta's value statistics cannot remove operations needed to shadow older keys. Key-statistics pruning is safe
for a proven demanded key set (including key predicates), with trusted conservative statistics; unknown coverage
means read it. A join-derived key demand must include every potentially matching key. Value-dependent pruning
of deltas is allowed only after visibility, or with a documented equivalence proof, such as reading a complete
key/operation shadow stream separately before pruning payloads. ADR-0062's `Inexact` residual filter alone is
not such a proof. Base payload chunks may still be value-pruned, but that cannot discard matching delta inserts
or substitute for processing delta shadow keys.

For example, base `(a, open), (b, open)` and delta `upsert(a, done), delete(b)` with `state = 'open'` returns
neither a nor b even when delta statistics exclude `open`. A projected key-only scan, keyed read and cache query
must agree with the full scan. Optimizer pushdown is allowed only when it preserves this invariant.

Derived caches remain rebuildable ADR-0054 artifacts bound to pinned member versions and declared query
configuration. They must correct for every later source's changed keys: suppress obsolete entries, score new
winning rows, and update the corpus statistics used for BM25 as needed. A lagging cache cannot certify an exact
answer just by hiding deleted hits. If complete correction is unavailable, use an explicitly selected exact
scan path or refuse with a coverage error naming the source; never silently serve stale hits.

## D4 — Query shapes are explicit and cannot be exchanged

Use documented SQL patterns with explicit candidate relations and subqueries, rather than three new storage
primitives. Function signatures are to be finalized with #769, #775 and #776; their required contract is:

| Function | Input and filter order | Output and cut |
|---|---|---|
| `vec_topk` | Visible candidate relation; candidate predicates before scoring | Exact distance order, then k |
| `bm25` | Visible candidate relation; candidate predicates before scoring | Exact score order, then k |
| `neighbours` | Visible seeds and visible edges; declared edge predicates before expansion | Reachable node keys |

Both ranking functions remove superseded and deleted keys **before** the global cut. They return min(k, eligible
scorable rows); missing/NULL vectors or absent searchable text are excluded by the declared scoring contract.
Vector dimensions, metric and invalid-number policy come from #768/#769; the function refuses an incompatible
configuration. BM25's corpus is the full visible text collection at the snapshot; candidate predicates restrict
results, not document-frequency statistics. Ties use ascending canonical declared-key order, after ascending
vector distance or descending BM25 score. The canonical key comparator must be shared with #780.

This is the exact contract. Approximate search, if exposed by #769, must be a separately declared mode with its
own recall contract and cannot be substituted for exact ranking. Per-member top-k followed by hiding superseded
keys is rejected. An exact implementation may exhaust visible candidates or use a proven global stopping bound;
a fixed overfetch multiplier proves neither completeness nor k surviving rows.

`neighbours` requires explicit direction, edge type/predicate, hop bound and seed-inclusion choice. It returns
distinct reachable keys, deduplicated across paths, with cycles bounded by the hop limit. A predicate on returned
nodes is applied after reachability unless explicitly declared as a traversal barrier; those are different
operations. SQL joins can later create multiplicity, but paths must not duplicate a node in a ranking candidate
set. Edge collections and referenced node collections are separate declared snapshot dependencies.

Let V be visible nodes, P the relational predicate, T the explicitly parameterized traversal, and R the exact
vector ranking. Each of these is a legitimate, different statement pattern:

1. **Eligible-set top-k:** form E = V satisfying P intersect T(seeds); return R(E, k).
2. **Seed-then-expand:** take R(V, k), traverse from those seeds, then join to V and apply P. The final result
   need not contain k rows and is not promised to be the globally nearest eligible set.
3. **Expand-then-rank:** form C = T(seeds), take R(C, k), then join and apply P. An outer P is after the cut;
   explicitly moving P into C instead expresses eligible-set ranking. This placement must be shown in docs.

A SQL `WHERE` outside an explicitly ranked subquery is post-ranking; an explicit candidate predicate is
pre-ranking. The optimizer may preserve or optimize a shape but cannot move a filter, top-k or traversal across
these boundaries unless equivalence is proven. The same ordering rule applies when BM25 and vector ranking
appear together: nesting and candidate relations specify the cuts; there is no implicit hybrid-score fusion.

## D5 — A private extra delta uses the same source interface

Admission can attach **one** caller delta per collection entry, bound to the selected version and admitted writer
watermark if any. It is Arrow batches in S with the #781 operation envelope, including deletes and redirects,
validated exactly like committed operations. The handle owns or retains immutable buffers until completion.
It is the newest source, writes nothing, advances no ref, and is invisible to every other statement. Reusing
an entry in aliases shares this overlay; different overlays require explicitly different entries.

The result must equal committing those operations on top of the same admitted state and querying that state
with the same function configuration. This includes text statistics, embeddings and graph adjacency, not only
relational scans. Cache correction or explicit refusal follows D3. Sealed-member key pruning still applies;
adding an overlay is not permission to scan every sealed payload. Caller deltas carry a required explicit byte
and row cap, checked before execution, including retained Arrow backing allocations rather than just slices.
Exceeding a cap is an actionable resource error, never truncation. Numeric default caps remain an owner question.

## Memory, integrity and failure costs

ADR-0062 §3 still bounds the physical scan's rows in flight. It does not bound the newest-per-key map, graph
visited set, exact ranking candidates or cache correction. Charge those allocations and retained sources to a
statement budget with a declared byte cap; shared buffers are accounted once. Until spill is explicitly
implemented and verified, exceeding the budget returns a resource error and releases pins/handles. Do not claim
constant RSS because deltas are usually small. #904's chain limit bounds chain length, not key width or bytes.
DataFusion's memory pool must include the adapter's allocations rather than hide an untracked hash map.

Sealed reads retain ADR-0062 §7's integrity modes and limits; fragment reads check born digests under #910.
Caller buffers are schema-validated, not represented as sealed or signed data. Cancellation and source errors
terminate execution and release resources; streamed rows before an error are not a successful complete result.
Exact correction can cost a full candidate scan and text-statistics recomputation. Statement pins can delay gc;
large overlays and long graph traversals can exhaust the declared budget. These costs belong in public query docs.

## Required primitives and existing owners

These are requirements with tracked owners, not claims that the proposed integrations already exist.

| Primitive / kit need | Existing issue or decision | Boundary here |
|---|---|---|
| Streaming sealed provider and collections | #654, #666–#668, ADR-0062 | Reuse scan, integrity and adapter |
| Declared keys, keyed references and encoded lookup | #780, #903 | One key comparator and lookup path |
| Base/deltas, operation semantics and compaction | #781 | Consume its validated format |
| Small-row layout, chain limits and retention | #904, #906 | No adaptive layout; pins outrank retention |
| Collection refs, member closure, history and pins | #947, ADR-0067; #946 | One repository versioning story |
| Durable small commits and cost proof | #905, #911; #798, #907 | No second commit point designed here |
| Committed unsealed snapshot and taps | #910, #794, #908 | Taps alone are not snapshot protection |
| Wide row-aligned vector columns | #768 | Shared by kit embeddings and dogplet-histo embeddings |
| Vector search and full text | #769, #775; #778 | Visibility and candidate semantics apply |
| Edge tables and adjacency queries | #776 | Query traversal over visible edge/node rows |
| First-class tree/graph schemas and node references | #580 | Distinct from #776's query cache; reuse keys/refs |
| Consumer dependency on the Vortex patch | #758 | No alternate storage engine |
| Declared loss in sequenced lanes | #962 (indexed by #945) | Writer concern; no inferred lost rows |

Issue #768 decides native wide-vector representation, determinism, dtype coverage and statistics, including its narrow
vector question. #580 decides domain tree/graph conventions (and its polyline/mesh requests), not this provider.
Do not invent an embedding encoding or graph file format here. Workspace branching, conflict detection and merge
remain kit's responsibility (ADR-0067 D9); this provider only evaluates the supplied prospective merge delta.

## Options considered

| Option | Decision and reason |
|---|---|
| Immutable statement context plus shared logical resolver | Chosen: scans and functions agree on one visible state |
| Resolve `current` for every scan/function | Rejected: flush between reads yields a mixed statement |
| Plain union under ADR-0062, dropping `op` | Rejected: duplicate keys and resurrected deletes |
| Weaken identical-schema validation for every collection | Rejected: hides actual schema errors in cohorts |
| Filter each member before resolving keys | Rejected: the overwritten `open` fixture returns stale rows |
| Cut per-member top-k then suppress keys | Rejected: misses eligible rows and can underfill k |
| One implicit hybrid query shape | Rejected: moving rank/filter/traversal changes the result |
| Separate query engine or application-owned logical merge | Rejected: duplicates visibility across readers |
| Unbounded delta hash map or assumed-small overlays | Rejected: no honest memory contract |
| Transparent compatibility layer for earlier layouts | Rejected: alpha requires a correct declared model |

## Conformance fixtures and implementation proof

These are required future executable tests under #944, not tests claimed to run in this design-only change.
Each implementation sub-issue must demonstrate its test failing before its change, then passing with real exit
codes. Compare with a simple independent full replay and exhaustive scoring oracle, with pruning enabled/disabled.

| Test | Fixture and assertion | Criterion |
|---|---|---|
| Snapshot reuse | Aliases and functions share pins during publication | D1 / #944 |
| Schema modes | Union rejects mismatch; keyed envelope resolves S; malformed delta refuses | D2 / #944 |
| No resurrection | a becomes done, b deleted; filter open with pruning returns neither | D3 / #944 |
| Key pruning | Key, IN and join counters show only covering chunks read | D2–D3 / #781, #903 |
| Complete ranking | Old hits overwritten/deleted; k eligible winners remain; return k | D4 / #944 |
| Ties and paths | Ties, multiple paths, cycle, deleted edges; stable distinct keys | D4 / #776 |
| Three hybrid shapes | Each D4 pattern includes relational, traversal and vector steps | D4 / #944 |
| Live writer | All three row sources overwrite each other at fixed W | D1–D2 / #944 |
| Two collections | Join while flush and compaction publish; one captured version/watermark per side | D1 / #944 join |
| Private delta | Overlay equals committed oracle; other statement unaffected; no writes | D5 / #944 |
| Overlay caches | Correct changed keys or refuse; count sealed key pruning | D3–D5 / #944 |
| Lifetime/budgets | gc, flush, cancellation, stale pins, cap rejection; retained bytes live | D1 / #910 |

The hybrid fixture uses visible nodes a,b,c,d with vector distances 0,1,2,3 to the query; P rejects b and accepts
a,c,d. Nodes s and x have no scorable vectors. Directed edges s→b, s→c, s→x, x→c, a→d and b→c use seed exclusion
and hop bound 2. For k=1,
eligible-set returns c, seed-then-expand starts at a and returns d, expand-then-rank cuts to b then P returns
empty. Add a deleted edge s→a, an obsolete row scoring ahead of a, tied candidates resolved by key, and a cycle
c→s. The oracle must replay these changes before enumerating paths and scoring. BM25 and nested text/vector cuts
get analogous fixtures; candidate filtering must not accidentally recompute BM25 on a smaller corpus.

## Ordered implementation sub-issues (list only; do not file)

All steps remain under #944 unless a primitive's existing owner is named. Each is a separate reviewable change
of **at most 400 changed lines including tests and documentation**; split further before implementation if needed.
No step bypasses prerequisite #666–#668, #780, #781, or ADR-0067's required repository primitives.

1. Snapshot context types, explicit dependency registration and alias-reuse tests (≤300 lines).
2. Repository admission roots using ADR-0067 pins, cleanup API and cancellation tests (≤350 lines).
3. Writer snapshot adapter and atomic sealed/suffix coverage tests, after #905/#910 (≤400 lines).
4. Logical schema/envelope validation and ordinary-union refusal tests (≤300 lines).
5. Shared precedence and newest-operation resolver plus replay oracle (≤400 lines).
6. Base anti-join, safe projection/limit behavior and overwritten/deleted regression (≤350 lines).
7. Key-demand routing to #903, pruning counters and keyed joins/IN tests (≤350 lines).
8. Budget accounting, cap failures, retained-buffer accounting and resource docs (≤350 lines).
9. Caller-delta admission, private lifetime and commit-equivalence tests (≤350 lines).
10. DataFusion context propagation and filter-boundary tests across scans/subqueries (≤350 lines).
11. Exact vector visibility/candidate adapter and k-completeness tests, after #768/#769 (≤400 lines).
12. BM25 snapshot statistics/correction adapter and cache-refusal tests, after #775 (≤400 lines).
13. Graph visibility, traversal parameters and duplicate-path tests, after #776 (≤400 lines).
14. Caller-delta vector/text/graph correction coverage and refusal integration tests (≤350 lines).
15. Three hybrid SQL patterns, brute-force oracle and optimizer-boundary tests (≤400 lines).
16. Two-collection publication, gc/flush/compaction lifetime tests and public examples (≤400 lines).

This orders #944's integration, not the owner's overall #778/#945 feature priorities. Before a dependent step,
its primitive must have the required accepted design and implementation. This ADR does not file speculative
sub-issues or turn design acceptance into completed feature acceptance.

## Open questions for the owner

- **Who owns unflushed committed rows (#905)?** Recommend tessera owns the durable reader's memory snapshot;
  allow the same immutable source interface for an embedder-owned view and for #910 fragments. Cost: tessera must
  retain/account buffers and coordinate flush lifetimes. Embedder ownership instead requires kit to prove coverage
  and commit identity; neither an ingress tap nor arbitrary Arrow batches establish durability. The provider
  interface is decided here; assigning ownership is not.
- **Must independent writers expose a globally atomic cross-collection cut?** Recommend per-collection snapshots
  with a disclosed vector of watermarks initially, refusing requests for a stronger guarantee without a supplied
  coordinator. Cost: joins may observe causally inconsistent application states; kit must coordinate writes or
  supply an admission token for cross-collection invariants. A global guarantee needs a commit/admission protocol
  beyond this ADR, tracked as #944's existing cross-writer open question.
- **What default memory and caller-delta limits fit kit?** Recommend mandatory explicit byte/row caps initially,
  with fail-on-exhaustion and no spill promise. Cost: callers configure limits and large queries can fail; automatic
  spill would require a separately designed, tested resource and integrity contract. Numeric defaults and whether
  newest-per-key spill is required remain #944's memory/extra-delta questions, not invented performance claims.

The query-shape API choice is resolved by D4's explicit SQL patterns. These three owner choices remain visible
under #944/#905; this Proposed ADR does not silently settle them or block recording the rest of the design.
