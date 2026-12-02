# ADR-0069 — One provider for a keyed collection

Status: **Proposed** (2026-11-30). Design only for [#944](https://github.com/vig-os/tessera/issues/944),
including its caller-delta comment; [#945](https://github.com/vig-os/tessera/issues/945) indexes the kit's requests.
Extends [ADR-0062](0062-streaming-table-provider.md) §§3, 4 and 6. Uses
[ADR-0067](0067-collection-refs-version-edge-and-gc-through-members.md) for typed refs, collection versions,
member closure, pins and history. Owner decisions of 2026-12-01 require Tessera-owned committed memory,
a global atomic cut and defaults plus spill; companion [ADR-0070](0070-global-atomic-query-cuts.md) and
[ADR-0071](0071-query-memory-and-verified-spill.md) define their protocols. The ADRs remain Proposed; the owner's
requirements do not accept every proposed mechanism or kit's acquisition ADRs by implication.

## Context and scope

A keyed collection must expose one logical table across sealed base and deltas (#781), committed unsealed
fragments (#910), and Tessera-owned unflushed committed rows (#905). Reading each independently permits mixed
versions, resurrected rows and incorrect top-k results. A caller also needs to query a version plus a private
extra delta before committing a merge. One statement may combine relational constraints, graph traversal and
ranking; their order changes the answer.

This ADR decides read composition; ADR-0070 supplies the commit/admission protocol and ADR-0071 supplies spill.
It does not invent a branch mechanism, content merge or replacement for the sealed data formats.
The #781 design owns operation encoding, redirects, within-delta conflicts, base compatibility and compaction.
The provider consumes that validated contract; it must refuse an ambiguous order or unsupported operation.
Implementation waits for #666–#668, #780 and #781 as #944 requests. Green-field alpha correctness takes precedence
throughout: no compatibility adapters or migration verbs.

## D1 — A statement owns an immutable snapshot

Before physical planning or any data read, admission enumerates every tessera collection dependency, including
those inside joins, subqueries and table functions. It requests **one global cut token** from ADR-0070 for the
whole read set, checks its typed collection targets and sealed member hashes, and creates an immutable context.
Repeated references and aliases reuse the same entry. Explicit version addresses stay explicit; two intentionally
different versions of
one lineage are different entries. A function must declare dependencies at admission; a dynamically discovered
collection absent from the context is an error, never a late read of `current`.

Each entry records the collection `manifest_hash`, ordered base/delta member pins, logical schema and declared
key, the global cut token and logical revision, writer/source identities, cut-certified committed coverage W,
the sealed coverage boundary, fragment handles and any admitted memory source. All scans, `get_many`, key joins,
key `IN` lookups, `bm25`, `vec_topk` and
`neighbours` receive this context. None resolves a mutable ref during execution. Prepared statements acquire a
fresh context on each execution, never at preparation. An explicit version without a writer source reads sealed
members only; attaching a source requires its declared parent version to match that entry.

**Proposed repository primitive: a shared GC lease, not a durable statement pin.** Today's repository readers
take no lock (`tessera-io/src/repo.rs:36`); `set_pin`/`remove_pin` take the exclusive writer lock
(`tessera-io/src/repo/pins.rs:49`, `:86`) and write durably. Source citations checked against `origin/dev`
`a3dccd0f` (2026-12-01).
Neither supplies the read protection needed here. Add a separate, stable `gc.lock` file, created durably at
repository initialization. Admission opens it **read-only** and acquires an OS shared `flock` before resolving
any ref or address. The statement retains that open-file lease until all scans, functions and asynchronous
read tasks have stopped, including cancellation and errors. No ref is written, no fsync is performed, and no
writer lock is acquired by statement admission. Multiple readers, including separate processes, share the lease.
ADR-0070 separately requires a coordinator-certified committed cut; the lease itself is not a commit barrier.

Every repository reclamation path, including gc and future #906 retention deletion, takes the **writer lock
first**, then attempts a **nonblocking** exclusive `gc.lock`. If a reader holds a shared lease, gc releases the
writer lock immediately and returns `GcBusy` before marking or sweeping. On success it holds both locks through
marking and sweeping. No path may wait for `gc.lock` while holding the writer lock, upgrade a shared lease, or
retry automatically. Readers take only a shared lease, so there is no wait cycle. Ordinary commits, ref advances
and pins do not require the exclusive GC lease; ADR-0070 adds their outer coordinator fence. Commit preparation
and recovery hold shared leases too. New preparation returns `CommitPreparationBusy` while gc has the exclusive
lease or a drain intent; existing prepared work drains as ADR-0070 specifies. A reader's lease
therefore preserves every object it resolves even if its lineage is forgotten or compacted.
The lease protects the whole repository's objects, not only the selected roots; member closure remains checked.
Fragment and memory handles separately retain bytes outside the repository through flush/seal (#910).

Admission uses nonblocking shared lease acquisition; a conflicting collector returns `SnapshotBusy` before
any ref is resolved. Reclamation's exclusive attempt is also nonblocking; waiting for the writer lock does not
hold `gc.lock`, so queries continue during a long commit ahead of gc. Once gc holds both locks, new statements
return `SnapshotBusy` instead of queuing behind its sweep. There is no sweep-duration bound. A long-running
reader can indefinitely defer reclamation. ADR-0070's drain intent blocks new shared-lease holders, including
commit preparations; a stalled existing holder can still delay gc without bound and is reported explicitly. There are no
automatic retries or expiry guesses. The OS releases the lease when the last descriptor closes, including
after a crash; use close-on-exec, do not pass handles to child processes, and account for inherited descriptors
after fork.
Independent statements use independent open-file descriptions, so dropping one cannot unlock another's lease.

This is a **repository layout 3 proposal**, extending ADR-0067 D1 with the required `gc.lock` file and marker
`tessera-repository 3`. `open` refuses a missing/nonregular lock file or any other layout; it never creates or
repairs one on a read. The file is never replaced or unlinked during repository use. ADR-0070 requires layout 4 for
the global-cut provider; a combined implementation can ship that layout directly.
The lease alone at layout 3 cannot enable the provider. Earlier tools cannot participate and must refuse it; no
compatibility path or migration verb is introduced. The GC lease adds no ref namespace, reserved name or prefix:
ADR-0067's user pins remain solely durable user-selected gc roots.
A read-only repository mount works when its local filesystem supports shared `flock` on a read-only descriptor;
no writable registration directory is required. As with the writer lock, the contract excludes NFS and other
filesystems without coherent local advisory locking. Unsupported locking refuses snapshot admission, never
silently downgrades protection. Object-store reader coordination needs a separately accepted protocol under
issue #288 before concurrent reclamation there is supported.

Missing or wrong-kind members, failed verification, or an unavailable complete global cut refuse the statement,
never a smaller result. Leases preserve storage lifetime, not a global transaction cut or new integrity promise.

For an open source, the global token selects its sealed representation and committed suffix at domain cut C.
Flush publication cannot create a gap or duplicate coverage: the token's folded-through domain commit sequences
exclude exactly the operations already represented in sealed deltas. The handle preserves this mapping for its
lifetime; a later flush can publish another `current` without changing it. This is a #905/#910 integration
requirement, not permission to infer order from timestamps or read a mutable stage directory.

**Global atomic cut (owner decision, 2026-12-01).** Every collection, independent writer, relational scan,
lookup and text/vector/graph function in a current-state statement uses ADR-0070's one token. A committed
multi-collection transaction is visible everywhere or nowhere at that token. The provider asks for the token,
per-collection sealed/suffix coverage and retained source handles from one immutable published catalog; it does
not compose writer watermarks itself. A cut covers a serial prefix of whole durable transactions, including
all writes acknowledged before admission. No unsynced, prepared or later operation is visible.

If the protocol is unavailable, recovering, spans incompatible domains, or cannot supply a complete cut, refuse
before execution with its typed cut error. Per-collection consistency is not an allowed degraded mode. Coverage
watermarks inside the token remain physical source boundaries, not independent choices of query version.
The shared GC lease preserves lifetime; ADR-0070 supplies visibility, publication and read-only admission.

## D2 — One logical schema and one visibility resolver

Keep ADR-0062 §6's identical-schema rule for ordinary multi-product unions. A declared #781 keyed collection is
a different registration mode, not an exception inferred from a column named `op`. Its base has logical schema S;
deltas have the validated #781 operation envelope over S. The provider checks key types, payload types,
nullability, base compatibility and operation validity before returning rows. It exposes S, not operation or
source bookkeeping columns. Delete payload absence must follow the operation contract, not fabricated SQL NULLs.
No implicit widening, column union or silent dropping of incompatible members is allowed.

**Nested collections:** ordinary cohort registration refuses a keyed collection at any nesting depth with a
`KeyedCollectionInCohort` error naming the member path, before any rows. ADR-0062 §6's depth-first flattening
must inspect collection kind/schema before descending; it cannot flatten a keyed collection into raw base and
deltas, even if the selected columns happen to match. Callers register that keyed collection explicitly through
this resolver and join/union its resolved relation themselves. This keeps ordinary cohorts' schema and row-count
contract simple and prevents bypassing deletes. Automatic routing through the resolver was considered; it would
require nested snapshot dependencies, logical statistics and explicit key scopes, so it is not implicit here.

Resolve visibility **per logical table across all its leaves and all admitted sources**, never independently
per leaf. Reuse [ADR-0064](0064-logical-tables-over-numbered-leaves.md) and
`LogicalTableView` (`tessera-io/src/multiblock.rs:39`) to identify each member product's ordered logical table.
Leaves remain physical scan/pruning units; keys can move between leaves after compaction, so leaf positions
cannot define visibility or precedence. A delete in one delta leaf must hide a base row in another leaf.

The engine-neutral resolver belongs in `tessera-io`; `tessera-query` adapts it to DataFusion, preserving ADR-0062's
crate boundary. Source adapters supply immutable Arrow batches, declared source identity, coverage and precedence.
All paths use the same resolver, including scans and #903 key reads. #780 supplies the declared key; a key join
or key `IN` list uses #903's encoded lookup rather than a filtered full scan when that path is available.

Precedence is: base, sealed deltas in the validated collection member order, committed suffix in domain commit
order through cut-certified W, Tessera's admitted unflushed committed view, then the caller's private extra delta.
Collection order, not a writer-local `seq` or wall clock, orders reusable sealed deltas across lineages (#781's
fork comment). Within each source use #781's declared conflict order; refuse unresolved duplicate operations.
Unflushed coverage must identify which commits are already represented below it, preventing double application.
Every committed source is restricted to the same global cut; caller-supplied views require its commit identities.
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
distinct reachable keys, deduplicated across paths, emitted in ascending canonical declared-key order (#780).
This requires sorting/accounting the result, not promising traversal-discovery order. Cycles are bounded by
the hop limit. With seed inclusion disabled, seed keys are never emitted, even if reached again through a cycle;
they can still be traversed. With inclusion enabled they are emitted once, including hop 0. A predicate on returned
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

Admission can attach **one** caller delta per collection entry, bound to the selected version, global cut token
and certified source coverage. It is Arrow batches in S with the #781 operation envelope, including deletes and
redirects, validated exactly like committed operations. The handle owns or retains immutable buffers until completion.
It is the newest source, publishes no state, advances no ref, and is invisible to every other statement.
Temporary writes for its private snapshot follow ADR-0071; they never become repository commits. Reusing
an entry in aliases shares this overlay; different overlays require explicitly different entries.

The result must equal committing those operations on top of the same admitted state and querying that state with the
same function configuration. This includes text statistics, embeddings and graph adjacency, not only relational scans.
Cache correction or explicit refusal follows D3. Sealed-member key pruning still applies; adding an overlay is not
permission to scan every sealed payload. Caller deltas use ADR-0071's built-in memory, spill-byte and file quotas; a
caller need not provide caps. ADR-0071 encrypts all spill regardless of classification or field definitions,
without tier lookup or classification admission refusal (owner decision, 2026-12-02). Their immutable batches may be
streamed into verified private runs before
execution to release retained memory. Account whole backing allocations, not just Arrow slices. Memory pressure
triggers spill; disk/quota/I/O or an indivisible unspillable value gives an explicit error, never truncation. Caller
deltas are labelled hypothetical changes on top of the one committed cut.

## Memory, integrity and failure costs

**Defaults plus spill (owner decision, 2026-12-01).** ADR-0071 defines the provider's managed workspace,
operator algorithms, default grants/quotas, BLAKE3 verification and crash cleanup. Every new resolver, graph,
rank, corpus-statistics and supported DataFusion spill consumer must use that shared workspace and store.
The seam takes an opaque cut/configuration digest and returns verified immutable runs; operators cannot use
an untracked map or DataFusion's unchecked scratch path. Crossing the memory trigger spills and continues,
rather than applying the rejected caps-and-fail policy to otherwise spillable state.

ADR-0062 §3 still bounds scan rows in flight, not variable-width decoded bytes or arbitrary DataFusion RSS.
ADR-0071 distinguishes managed reservations, source-cache retention, third-party allocations and disk peak.
Its proposed initial numbers are unmeasured defaults, with a required reference-corpus validation step.
A missing writable spill root, corrupt run, full disk or unsupported non-spillable allocation fails explicitly;
no answer may change with grant size, run boundaries or memory pressure.

Sealed reads retain ADR-0062 §7's integrity modes and limits; fragment reads check born digests under #910.
Caller buffers are schema-validated, not represented as sealed or signed data. Cancellation and source errors
terminate execution and release resources; streamed rows before an error are not a successful complete result.
Exact correction can cost a full candidate scan and text-statistics recomputation. Statement leases can defer all gc;
large overlays and long graph traversals can exhaust the declared budget. These costs belong in public query docs.

## Required primitives and existing owners

These are requirements with tracked owners, not claims that the proposed integrations already exist.

| Primitive / kit need | Existing issue or decision | Boundary here |
|---|---|---|
| Streaming sealed provider and collections | #654, #666–#668, ADR-0062 | Reuse scan, integrity and adapter |
| Declared keys, keyed references and encoded lookup | #780, #903 | One key comparator and lookup path |
| Base/deltas, operation semantics and compaction | #781 | Consume its validated format |
| Small-row layout, chain limits and retention | #904, #906 | No adaptive layout; pins outrank retention |
| Collection refs, closure, history, user pins | #947, ADR-0067; #946 | One versioning story |
| Snapshot GC lease / global cut | #944; this D1, ADR-0070 | Lease and commit barrier are distinct |
| Default budgets and verified spill | #944; ADR-0071 | Accounted exact external operators |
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
| Per-collection watermark vector | Rejected by owner, 2026-12-01: requires a global atomic cut |
| Caller caps with fail-on-full state | Rejected by owner, 2026-12-01: requires defaults plus spill |
| Transparent compatibility layer for earlier layouts | Rejected: alpha requires a correct declared model |

### Snapshot protection alternatives and costs

| Option | Decision | Latency / read-only | Crash / multi-process |
|---|---|---|---|
| Shared OS GC lease | Chosen; repo-wide protection | One lock; read-only; busy errors | OS cleanup; local processes |
| Durable statement pins | Reject; writes per SELECT | Writer lock + fsync; no read-only | Stale roots; namespace |
| In-process registry | Reject; misses other readers | Cheap; read-only | Crash clears; one process |
| Persistent epochs | Reject; needs coordinator | Writable registration | Crash fencing across processes |
| GC grace period | Reject; query can outlast it | No admission writes | Live reader can lose objects |
| Shared writer lock | Reject; blocks commits | Read-only; writers stall | OS cleanup; local processes |
| GC lease before writer lock | Reject; equally safe | Rejects queries while waiting for commits | Same OS cleanup |

The chosen lease deliberately trades reclamation concurrency for simple, provable read-only and multi-process
correctness. It creates no durable roots or statement names. Per-object reader registration could permit gc
beside queries, but requires a separately designed writable coordinator and crash fencing; it is not silently
assumed to exist. A repository-wide lease also has an admission cost during gc: explicit busy errors rather
than hidden retry latency. Writer-first GC with a nonblocking lease attempt is equally sound and avoids the
lease-first order's unnecessary SELECT rejection while waiting for a long commit. A failed attempt holds the
writer lock only long enough to release it; it never waits on a reader. Existing user pins retain ADR-0067's
durable retention/history meaning.

## Conformance fixtures and implementation proof

These are required future executable tests under #944, not tests claimed to run in this design-only change.
Each implementation sub-issue must demonstrate its test failing before its change, then passing with real exit
codes. Compare with a simple independent full replay and exhaustive scoring oracle, with pruning enabled/disabled.

| Test | Fixture and assertion | Criterion |
|---|---|---|
| Snapshot reuse | Aliases and functions share versions and lease during publication | D1 / #944 |
| Nested keyed cohort | Reject keyed member at depth 1 and 3 before flattening or rows | D2 / #944 |
| Logical table scope | Delta delete/upsert in another leaf hides old base key | D2 / ADR-0064 |
| Schema modes | Union rejects mismatch; keyed envelope resolves S; malformed delta refuses | D2 / #944 |
| No resurrection | a becomes done, b deleted; filter open with pruning returns neither | D3 / #944 |
| Key pruning | Key, IN and join counters show only covering chunks read | D2–D3 / #781, #903 |
| Complete ranking | Old hits overwritten/deleted; k eligible winners remain; return k | D4 / #944 |
| Ties and paths | Ties, multiple paths, cycle, deleted edges; stable distinct keys | D4 / #776 |
| Three hybrid shapes | Each D4 pattern includes relational, traversal and vector steps | D4 / #944 |
| Live writer | All sources resolve at one global C and certified coverage | D1–D2 / #944 |
| Two collections | Independent writers and flush/compaction never produce a mixed cut | D1 / ADR-0070 |
| Private delta | Overlay equals committed oracle; private, no repository writes | D5 / #944 |
| Overlay caches | Correct changed keys or refuse; count sealed key pruning | D3–D5 / #944 |
| Lifetime/budgets | gc, flush, cancellation, spill; retained bytes live | D1 / #910 |
| Spill equivalence | Force many runs/merges; exact same winners, graph and ranking | ADR-0071 |
| GC lease | Read-only and cross-process leases block gc, not commits; crash releases | D1 / #944 |

The GC fixture uses deterministic gates in separate processes: admit a read-only snapshot, use a writable
handle to forget its lineage and publish a compaction, then assert gc returns `GcBusy` without deleting anything
and an ordinary commit still
completes. Drop one of two independent leases; gc stays busy until the other and all its read tasks stop. Kill
the reader process and assert gc can acquire the lease after its last descriptor closes, with no stale records.
Hold a long commit at a deterministic gate, start gc waiting for the writer lock, and assert new queries still
acquire shared leases. After the commit releases, gc must return `GcBusy` and release the writer lock if any
reader remains, without marking or sweeping. With no readers, hold gc after both locks are acquired and assert
admission returns `SnapshotBusy` before any ref read.
Instrument filesystem mutations to prove SELECT creates no files, changes no pins and issues no fsync; test
missing lock files, unsupported locking, read-only mounts and old-layout refusal. The layout marker and lock
file must survive initialization crash injection together; an incomplete repository is refused, never repaired
by SELECT. The nested-cohort fixtures include a deleted key and a projection omitting `op`, so schema coincidence
cannot bypass the refusal. Graph fixtures assert canonical key order independently of path-discovery order.

The hybrid fixture uses visible nodes a,b,c,d with vector distances 0,1,2,3 to the query; P rejects b and accepts
a,c,d. The traversal seed is s for eligible-set and expand-then-rank. Nodes s and x have no scorable vectors.
Directed edges s→b, s→c, s→x, x→c, a→d and b→c use hop bound 2 and seed exclusion: seed keys are never emitted,
including when a cycle reaches s again. Seed-then-expand instead uses the ranked seed a. For k=1,
eligible-set returns c, seed-then-expand starts at a and returns d, expand-then-rank cuts to b then P returns
empty. Add the cycle c→s, a deleted edge s→a, an obsolete row scoring ahead of a, and tied candidates resolved
by key. The oracle must replay these changes before enumerating paths and scoring. BM25 and nested text/vector cuts
get analogous fixtures; candidate filtering must not accidentally recompute BM25 on a smaller corpus.

## Ordered implementation sub-issues (list only; do not file)

All steps remain under #944 unless a primitive's existing owner is named. Each step is **one commit of at most
400 changed lines including tests and documentation**, reviewed per commit; split further before implementation
if needed. Steps 1–3 form one PR, reviewed per commit, because the layout marker, reader lease and gc enforcement
must become available together. Their combined PR may exceed 400 lines; the limit applies to each commit.
Later steps can each land in their own PR.
No step bypasses prerequisite #666–#668, #780, #781, or ADR-0067's required repository primitives.

| Step | Change (tests and docs included) | Depends on | Line cap |
|---|---|---|---|
| 1 | GC lease layout scaffolding; global provider ultimately requires layout 4 | ADR-0067 layout 2 | 300 |
| 2 | Shared snapshot lease, descriptor lifetime, crash and multi-process tests | 1 | 350 |
| 3 | Writer lock first, nonblocking GC lease, busy errors and concurrency tests | 2 | 350 |
| 4 | Statement context, complete read set and global token admission | 2–3; ADR-0070 P8 | 350 |
| 5 | Register P9 source adapter in the provider; validate and propagate token coverage | 4; ADR-0070 P9 | 350 |
| 6 | Schema/envelope, nested-cohort refusal and logical-table scope tests | 4; #780, #781 | 350 |
| 7 | Shared precedence and newest-operation resolver plus replay oracle | 5–6 | 400 |
| 8 | Base anti-join, projection/limit behavior, overwritten/deleted regression | 7 | 350 |
| 9 | Key-demand routing, pruning counters, keyed joins/IN tests | 8; #903 | 350 |
| 10 | DataFusion context and filter boundaries; tracked workspace interfaces | 8; ADR-0071 S1–S4 | 350 |
| 11 | Default-budget/spill integration for resolver, retained buffers and joins | 10; ADR-0071 S8, S13 | 400 |
| 12 | Caller-delta admission, spillable private lifetime, commit-equivalence | 9, 11 | 350 |
| 13 | Exact vector adapter and k-completeness tests | 12; ADR-0071 S10; #768, #769 | 400 |
| 14 | BM25 corpus/correction adapter and cache-refusal tests | 12; ADR-0071 S11; #775 | 400 |
| 15 | Graph visibility, ordered keys, seeds and duplicate-path tests | 12; ADR-0071 S9; #776 | 400 |
| 16 | Caller-delta vector/text/graph correction and refusal tests | 13–15 | 350 |
| 17 | Three hybrid SQL patterns, spill oracle and optimizer boundaries | 13–16; ADR-0071 S14 | 400 |
| 18 | Global join/publication/gc/flush conformance, defaults and public examples | 17; P14–P15; S15–S16 | 400 |
| 19 | ADR-0062 extension and ADR-0067 layout/authority pointers | 18; P16; S17 | 150 |

P and S references in this table mean ADR-0070 and ADR-0071 steps respectively. Steps 6–10 supply the basic
interfaces/operators used by S8/S13; they do not release a caps-and-fail provider before step 11 integrates spill.
The dependency graph is acyclic: P1–P8 need only lease steps 1–3 and resource primitives S1–S7; S8 needs steps 6–8;
S13 needs step 10; step 11 then integrates both. End-to-end publication waits for both companions' release gates.

Step 3 also gates every future #906 repository deletion path: no reclamation may bypass the exclusive lease.
The layout marker must not ship ahead of GC honoring the lease; steps 1–3 land together as separate commits in
one PR reviewed per commit. A standalone lease requires all three; the global provider ships only with
ADR-0070's layout 4 and complete cut protocol. Each step stays within its cap.

This orders #944's integration, not the owner's overall #778/#945 feature priorities. Before a dependent step,
its primitive must have the required accepted design and implementation. This ADR does not file speculative
sub-issues or turn design acceptance into completed feature acceptance.

## Owner decisions (2026-12-01)

- **Tessera owns unflushed committed rows (#905).** Its durable reader owns the immutable in-memory snapshot;
  embedder-owned views and #910 fragments plug into the same source interface with certified committed coverage.
  Freeze/copy writer buffers before admission, account retained backing allocations once in the owning pool,
  and preserve each handle's bytes/mapping through flush. Cache eviction can use only the same cut's durable
  representation; physical bytes remain charged until the last reader/task releases them. ADR-0070 D5 and
  ADR-0071 D1 specify the ownership, retention and accounting obligations.
- **One global atomic cut across independent writers.** The per-collection recommendation is rejected. The
  provider must obtain ADR-0070's token and refuse if the complete cut is unavailable; it cannot independently
  sample watermarks. The companion's commit, CAS, recovery, multi-process and read-only protocol owns this seam.
- **Built-in defaults plus spill.** Explicit caller caps and fail-on-full are rejected as the normal behavior.
  ADR-0071 supplies default grants/quotas, exact external algorithms, an explicit private spill root, BLAKE3
  verification and crash cleanup. Its numerical defaults are proposed and unmeasured, with a measurement step.

The three former owner questions are decided above. The query-shape API remains D4's explicit SQL patterns.
Any further scope question discovered by a companion is listed in that companion, with recommendation and cost.
