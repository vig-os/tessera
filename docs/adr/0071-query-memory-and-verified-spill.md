# ADR-0071 — Query memory defaults and verified spill

Status: **Proposed** (2026-12-01). Companion to [ADR-0069](0069-keyed-collection-provider.md) and
[ADR-0070](0070-global-atomic-query-cuts.md), under [#944](https://github.com/vig-os/tessera/issues/944).
The owner's **built-in defaults plus disk spill** decision is binding (2026-12-01); the mechanisms and initial
numbers below are proposed. Extends ADR-0062 §3's scan contract rather than claiming a whole-process RSS bound.
Design only; no performance or corruption-injection results have been measured for this design.

## Context and contract

A newest-per-key map is not bounded because deltas are usually small. Graph visited sets, global exact ranking,
text statistics, retained Arrow buffers and DataFusion operators can also grow with input size. Defaulting to
explicit caller caps and failing at the first full map does not implement the owner's choice. These operators
must continue with verified external algorithms, preserving the same visible state and answer.

The engine-neutral workspace and spill store live in `tessera-io`; `tessera-query` connects DataFusion memory
reservations and spill consumers. An opaque cut/configuration digest binds temporary work to ADR-0070's token;
this storage layer does not implement the commit protocol. No spill file becomes a `.tsra`, a ref, a durable
commit or a substitute for the one canonical encoder. Temporary encoding can be versioned independently because
queries never resume it after a crash. Source integrity and authorization remain their existing contracts.

## D1 — Fixed defaults, reservations and scope

A query gets a managed-memory grant and finite disk/file quotas **without caller configuration**. Exceeding the
managed-memory high-water mark triggers spill, not immediate resource exhaustion. Callers may override limits
explicitly; no heuristic sizes them from host core count or silently raises a cap. Defaults are declared,
versioned query configuration. A token/plan records the effective configuration; the answer cannot depend on it.

| Setting | Proposed initial default | Basis / measurement status |
|---|---|---|
| Managed workspace per statement | 256 MiB | Engineering starting value; unmeasured |
| Spill trigger | 75% of managed grant | Leaves room to flush and merge; unmeasured |
| Executor managed pool | 1 GiB | Four default grants; unmeasured |
| Committed source-cache ceiling | 256 MiB within executor pool | Evictable before query admission; unmeasured |
| Concurrent admitted grants per executor | 4 | Finite aggregate admission; unmeasured |
| Live spill bytes per statement | 8 GiB | Finite disk use including merge peaks; unmeasured |
| Spill-root aggregate bytes across processes | 32 GiB | Four default disk quotas; unmeasured |
| Live spill files per statement | 64 | Includes unfinished outputs; unmeasured |
| Maximum merge fan-in | 16 | Limits simultaneous input buffers; unmeasured |
| Encoded frame target/maximum | 1 MiB | Bounded verification buffer; unmeasured |

These numbers are **provisional engineering defaults awaiting measurement**, not benchmark results or
owner-selected budgets. They are concrete placeholders pending S16: the implementation supplies them by default
and exposes overrides. Before accepting them for release, S16 measures a fixed corpus of small rows, wide strings,
embeddings, skewed keys, graph
cycles and joins on reference storage. Record peak charged memory, anonymous RSS separately, spill bytes/peak disk,
file counts, throughput and cancellation/cleanup time. Keep correctness gates deterministic; timings are reported,
not silently turned into acceptance thresholds. Any numeric change is reviewed with those results and updates
these public defaults. Never claim a measured crossover point or fit to a particular kit workload before that run.

Reservation occurs **before** managed allocation, including hash maps, keys, Arrow backing buffers retained by
this query, sort buffers, frontier/visited state, score statistics, proof indexes and I/O buffers. Retaining a
small Arrow slice charges its whole backing allocation. Shared buffers are charged once to the owning executor
pool and referenced by per-statement accounting; cross-query accounting cannot make real resident bytes disappear.
Producer/application allocations that remain owned elsewhere are not falsely included in a whole-process bound.
If a query retains them, its retention is accounted; dropping its reference does not claim the producer freed it.

Source caches owned by Tessera's durable reader have their own finite managed-pool reservations. A reader may
shed a committed-memory cache and read the same token's durable journal/fragment bytes instead; it cannot evict
an immutable source's only representation, change its watermark or call a newer source a cache miss. Public
metrics distinguish source-cache bytes, per-query working bytes and externally retained allocations.
Source-cache reservations count inside the executor pool; evict same-cut caches before granting workspace
rather than overcommitting it. Four full query grants leave no source-cache reservation. Handles
that cannot yet release bytes remain charged until their last task/reader actually stops (#910).

The grant includes separately reserved I/O/merge workspace computed from frame size, admitted fan-in and actual
batch allocations. New state production stops before consuming that reserve. At the trigger, flush sorted runs
and release resident state, then resume. If an allocation cannot fit, spill eligible state first. If even one
required indivisible row/value, decoder buffer or non-spillable third-party allocation cannot fit, return a typed
`UnspillableAllocation` error naming the operator and required reservation. This is not a fallback for an
otherwise spillable map.
The executor admits no more grants than its pool supports; excess admission gets `QueryCapacityExceeded`, not
an unbounded waiting queue or an untracked allocation. No query needs another query to release a merge buffer.

ADR-0062 still bounds physical scan rows in flight, not variable-width decoded bytes. Its reader state and
third-party decoder allocations must be measured separately and cannot be advertised as covered by this grant
unless their allocator/reservations are wired into it. This ADR makes the provider's new operator state bounded
and spillable; it does **not** promise a 256 MiB RSS ceiling for an arbitrary DataFusion plan. Unsupported external
operators and DataFusion's advisory pool remain explicit limits. S13 must integrate the supported joins/sorts;
any unsupported operator that needs spill is refused with its name instead of using an unchecked hidden store.

## D2 — One explicit spill location, with ownership and disk quotas

Default root: `$XDG_CACHE_HOME/tessera/spill`, or `$HOME/.cache/tessera/spill` when XDG_CACHE_HOME is unset.
An explicit `spill_root` overrides it. Resolve and validate that root once; no fallback to cwd, a repository
`tmp/`, `/tmp`, an in-memory filesystem or another volume if it is absent/unwritable. Create a private root with
mode 0700 when permitted; otherwise admission returns `SpillUnavailable` before reading data. An executor with
neither HOME nor XDG_CACHE_HOME must configure a root. Read-only repositories work because the spill root is
outside them; an environment with no writable spill backend cannot execute this default contract.

One randomly named job directory per statement has mode 0700 and a stable `job.lock`; data files have mode 0600.
Use descriptor-relative opens with no-follow/exclusive creation inside it, refuse nonregular files, and never
include keys, column values or source paths in filenames. A cut/config digest, schema, owner and format version
are recorded in job metadata. Local lock coherence is required, as for ADR-0069. Sharing a spill root over an
unsupported network filesystem is refused; it does not inherit repository fencing from #288.

The root's stable manager lock serializes directory creation, live disk reservations and orphan discovery across
processes. Each live job holds an exclusive OS `job.lock` independently of the coordinator/repository locks.
Creation holds the manager lock until the job directory, job lock and recognizable metadata are initialized;
cleanup holds it while classifying an interrupted initialization, so it cannot race a live unregistered job.
Directory ownership, reserved job-name grammar, expected file grammar and no-follow traversal are checked before
removal; unknown/foreign/symlinked entries cause a cleanup report, never recursive deletion outside owned jobs.
Never acquire spill-manager locks while holding repository locks. Query spill writes/cleanup hold no repository
writer lock. ADR-0070 prepares reservations and immutable run handles before publication; required source reads
inside its writer section use already reserved buffers/handles and no manager calls or new spill writes. Their
I/O latency remains a declared commit cost, not hidden asynchronous work.

Reserve bytes before writes, including unfinished runs, proof/index metadata, merged outputs **and their still
live inputs**, as well as unlinked files still open by tasks. A merge may temporarily need both input and output
space; 8 GiB is not an 8 GiB input-size promise. A file remains counted until all fds/mappings close. Root-wide
reservations are updated under the manager lock; on crash, reconstruct live reservations from recognizable job
metadata and allocated file lengths before admitting more disk use. Live writers reserve/extend lengths under
that lock before writing, so reconstruction cannot undercount an in-flight extension. Invalid live reservation
metadata stops new admissions with `SpillQuotaStateInvalid`; it is never treated as zero bytes. Reservations are
not free
space guarantees: ENOSPC, quota, permissions, short writes and I/O errors terminate the query explicitly.

Keep at most the declared file count, including unfinished outputs. Merge existing runs before opening another
would exhaust that count; reserve its output slot and buffers first. Fan-in can decrease to fit the available
memory/file grant without changing the comparator or result. A two-way merge is always the minimum supported
progress step; reject a caller override that cannot reserve it. Do not recursively hash-partition skewed data
until it happens to fit. The default executor pool bounds one executor, not all independent processes on a host;
the root disk quota is shared, while host-wide memory scheduling remains the embedding application's responsibility.

Spill files contain query values in plaintext under same-user filesystem permissions. BLAKE3 provides integrity,
not encryption. Where the source's confidentiality policy requires encrypted temporary storage, admission must
require a configured encrypted volume/backend or refuse; it cannot silently write decrypted values to this root.
No new cryptographic key lifecycle or secure-erasure guarantee is implied. This cost is documented with query
configuration, not buried in a scanner implementation.

## D3 — BLAKE3-verified immutable runs

Use a private, versioned, uncompressed Arrow IPC run encoding for temporary batches; it adds no sealed format.
A run consists of a canonical header, bounded encoded frames, an authenticated frame index and a footer. The
header binds the job nonce, cut digest, operator/config digest, schema hash, run ID and encoding version. An IPC
message may span several frames; each chunk is verified before entering the decoder. Bound any message assembly
and decoded batch with reservations, not the frame-size target: a value larger than one frame is allowed if it
fits the grant. A truly indivisible value larger than the grant follows D1's error. Unsupported types refuse
before a run is published.

For each frame, compute a domain-separated BLAKE3 leaf over header commitment, frame ordinal, encoded length
and exact payload bytes. Build a Merkle tree of leaves and store its proof index in the run. Finalize an
in-memory `RunDescriptor` binding header commitment, tree root, frame count, exact file length and index/footer
layout. Its root and bounded descriptor are retained in trusted managed memory; checksums stored only beside
the payload would let a swapped file certify itself. At most the file-count quota of descriptors is resident;
large per-frame indexes stay on disk and are authenticated against those roots. Build tree levels on disk with
a bounded streaming hash stack; tree construction cannot allocate one in-memory entry per frame.

A run is published to its operator only after all writes and footer completion succeed and its writable handle
closes. It is immutable thereafter. Fsync is not required for query-local scratch: a crash aborts, rather than
resumes, the query. Failure to complete a run discards it and fails the query; no partially written run becomes
input. For an orderly read:

1. Check file length, header, index layout and footer against the in-memory descriptor before opening its cursor.
   Reject truncation, unexpected trailing bytes, wrong schema, cut, operator, ordinal or encoding version.
2. Read one frame and its proof into reserved buffers. Verify the BLAKE3 leaf and Merkle path against the retained
   descriptor **before** Arrow decoding or returning any row from it. Use the same verified bytes for decoding,
   avoiding a verify-then-reread window. Validate Arrow IPC lengths/types as well; a digest is not a parser check.
3. Release the verified buffer only after decoded batches no longer reference it. Count both when decoding copies.
   A corrupt proof/index is a query failure, never a reason to skip a frame or trust it without verification.

Integrity covers every frame consumed; a LIMIT that never reads a frame does not assert its payload was checked.
The file's declared structure/length is checked at cursor open. BLAKE3 is anchored in live descriptors and detects
bit corruption and run swapping; this is not protection against compromise of the query process itself. No rows
from a failing frame are emitted. Previously streamed valid rows do not turn a later failed query into success.
File reads/writes and proof verification errors propagate; there are no corruption retries or silent recomputation.

## D4 — External algorithms preserve visibility and query semantics

Use deterministic external sorts and streaming merges as the common primitive, not an unbounded in-memory map
with a spill flag. The comparator, null policy, canonical key order and numeric evaluation are shared between
memory and disk paths. Memory pressure changes run boundaries and merge trees, never operation precedence,
filter position, candidate eligibility or the top-k cut.

| State / operator | Required external form |
|---|---|
| Newest per key | Sort by declared key and descending validated source/commit precedence; stream winning op |
| Base anti-join / lookup | Merge sorted winning shadow keys with base/key-demand streams across all leaves |
| Graph frontier/visited | External key sort/unique per frontier and merge against visited keys, with hop bound |
| Exact vector/BM25 rank | Stream visible candidate scoring, sort by score then canonical key, apply global k |
| BM25 corpus statistics | External term/document reductions over the full visible corpus, not filtered candidates |
| Supported joins/aggregates | Reserved DataFusion consumers using the verified store/adapter |
| Large source/catalog metadata | Indexed immutable descriptors; evict/replay against the same cut, never current |

Keep winning delete/redirect keys in shadow streams; never filter them away before resolving visibility. Any
within-source ties follow #781's validated contract; unresolved ties still refuse. Traversal uses declared hop
semantics and deduplicates paths; final node output remains in canonical key order. A graph larger than memory
is not permission to truncate its frontier or stop discovering candidates. D4 of ADR-0069 still distinguishes
eligible-set, seed-then-expand and expand-then-rank in both execution modes.

Floating scoring uses a fixed per-row component order and fixed arithmetic policy from #769/#775. Reductions
whose rounding could change scores must use the same deterministic order/accumulator with and without spill;
DataFusion's arbitrary partition reduction is not an equivalence proof. Integer counts use checked arithmetic,
including global text statistics. Score ties, NULL/NaN handling and redirects use the same declared rules. Spilling
may change physical output order only where SQL declares no order; declared ranking and `neighbours` order stay
identical. Result determinism is required; temporary filenames, run bytes and metrics need not be deterministic.

DataFusion's own unverified spill path cannot remain an escape hatch for supported operators. The adapter must
supply a verified spill consumer/store or implement those operators through the shared primitives, and route
reservations to the same pool. If a third-party operator cannot obey that contract, its unsupported spill need
is an explicit error documented for that operator. Do not claim that setting DataFusion's memory limit alone
bounds all allocations or authenticates all its scratch files.

## D5 — Completion, cancellation and crash cleanup

Normal completion/error/cancellation first stops producers and joins outstanding I/O, then closes all run
readers/mappings and deletes owned runs/job metadata before releasing `job.lock`. Return disk reservations only
when the files and final open references are gone. Cancellation is cooperative with the executor, not permission
to delete a buffer still in use. Repository/cut leases stay alive until all source reads stop; their release is
independent of spill cleanup success. Cleanup failure reports the job path/operation without exposing row values.

At executor startup and before admitting a new job, sweep recognizable stale jobs under the root manager lock.
Attempt `job.lock` exclusively and nonblockingly: a busy job is live, regardless of its age; leave it alone.
A free lock permits validation and removal of that job's owned files. An interrupted initialization with no job
lock can be removed only while the manager lock excludes creation and ownership/grammar checks prove it is an
owned partial job. A malformed or foreign directory is reported for explicit operator action, never guessed away.
No PID-reuse, timestamp, lease-expiry or inactivity threshold authorizes deletion of a live job.

A crashed process's kernel locks release after its last descriptor closes; do not pass spill locks through exec
or fork, and retain/account inherited descriptors until closed. Crash artifacts are not replayed as a query;
the next sweep deletes them and reconstructs the root quota. If no executor restarts, files can remain until an
explicit cleanup command invokes this same sweep. There is no promised autonomous cleanup while all processes
are down. Independent user/session identities have separate roots and must never remove each other's files.

## Costs and rejected alternatives

Spill adds encode/decode, BLAKE3/Merkle proof work, disk I/O and merge passes; space can peak near input plus
output of a merge. Cleanup can fail, disks can fill, large indivisible values can exceed a grant, and long source
leases can retain journal data outside the spill quota. Disk quotas do not include canonical repository bytes;
Issue #910 source-retention metrics remain separate. Default spills make ordinary operator growth executable, not an
unlimited-memory/disk promise. No spill performance numbers have been measured for this proposal.

| Alternative | Decision and reason |
|---|---|
| Defaults plus verified external algorithms | Chosen per owner, 2026-12-01; bounded working state and exact results |
| Mandatory caller caps with fail-on-full map | Rejected by owner, 2026-12-01; no usable default or spill behavior |
| Unbounded maps / host-sized budgets | Rejected; data/core count can drive process memory without a declared bound |
| Default DataFusion spill without integration | Rejected; advisory accounting and no anchored BLAKE3 contract |
| Checksums only inside each mutable spill file | Rejected; a swapped file can self-certify without a live root |
| Hash whole run, reread unchecked bytes | Rejected; a second read can differ after verification |
| Trust same-user scratch without hashing | Rejected; storage corruption still changes answers |
| Spill beside repository objects or into implicit `/tmp` | Rejected; read-only failure, namespace and quota surprises |
| Retain/replay scratch after crash | Rejected; adds a durable query-resume protocol that was not requested |
| Evict live jobs by age | Rejected; slow readers still own bytes and locks |
| Approximate rank or partial graph under pressure | Rejected; changes ADR-0069's declared result |

## Conformance and proof

These are required future tests under #944. Each implementation step must show a pre-change failure and a
post-change pass with actual exit codes; no runtime implementation is included in this documentation change.

| Test | Required result |
|---|---|
| Forced spill equivalence | Small and large grants match full replay oracle for overwrites, deletes and redirects |
| Hybrid modes | Each relational/graph/vector pattern matches oracle with and without forced multiple merge passes |
| Stable numeric result | Ties, score boundaries and corpus stats agree across budgets, run boundaries and partitions |
| Accounting | High-water managed reservations stay within grant; shared Arrow slices charge retained buffers |
| Progress on skew | One dominant key and giant frontier use external merge, never recursive partition retries |
| Quotas | Merge peaks, unfinished output and open-unlinked files count; ENOSPC yields error, never truncated result |
| Tampering | Payload/header/proof/index/footer/length/run swaps fail before a row from the affected frame |
| Invalid IPC | Correctly hashed malformed lengths/types refuse without an unbounded allocation |
| Cancellation | Stop at read/write/merge gates; tasks join, references close, reservations return exactly once |
| Crash cleanup | Kill at each creation/write/finalization seam; next sweep removes only proved orphan jobs |
| Concurrent processes | Busy old job survives cleanup; shared disk reservations prevent over-admission |
| Read-only repository | Query spills only in configured root; no repository mutation; absent backend refuses early |
| Failure limits | Oversized indivisible value and unsupported operator identify their exact non-spillable need |
| Source eviction | Dropping a memory cache reads the same durable cut; reader-principal charges persist until close |
| Default selection | Reference run records managed/RSS/disk costs separately; review defaults |

## Ordered implementation sub-issues (list only; do not file)

All are under #944; each step is one commit with at most 400 changed lines including tests and docs, reviewed per
commit and split further if needed. S1–S7 form one PR reviewed per commit so no unchecked spill backend ships.
The provider enables spill only after the operators it supports have conformance coverage through S15.

| Step | Change | Depends on | Line cap |
|---|---|---|---|
| S1 | Default configuration, grants, validation and metrics schema | ADR-0062 scan budgets | 300 |
| S2 | Reservation pool, Arrow-retention accounting and reserved merge workspace | S1 | 400 |
| S3 | Private roots/job locks, cross-process disk/file quota reservations | S2 | 400 |
| S4 | Header/frame codec and BLAKE3 Merkle descriptor/proof verification | S2–S3 | 400 |
| S5 | Bounded verified run writer/reader, publication and corruption tests | S4 | 400 |
| S6 | External sort runs and bounded merge primitive | S5 | 400 |
| S7 | Completion/cancellation/orphan cleanup and creation-crash tests | S3, S5–S6 | 400 |
| S8 | Newest-per-key external resolver, shadow keys and base anti-join | S6–S7; ADR-0069 steps 6–8 | 400 |
| S9 | Graph frontier/visited external operators and canonical node order | S8; #776 | 400 |
| S10 | Exact ranking spill adapter and deterministic score ordering | S8; #769 | 350 |
| S11 | BM25 external statistics and fixed reduction-order tests | S8; #775 | 400 |
| S12 | Committed-source/catalog metadata eviction to same-cut durable ranges | S6–S7; ADR-0070 P8–P9 | 350 |
| S13 | Supported DataFusion sort/join/aggregate spill integration and errors | S6–S8; ADR-0069 step 10 | 400 |
| S14 | Forced-spill hybrid/replay oracle and budget/run-boundary matrix | S9–S13 | 400 |
| S15 | Multi-process quota, cancellation, crash and read-only conformance | S7, S14 | 400 |
| S16 | Reference-corpus measurements and reviewed initial default selection | S15 | 350 |
| S17 | Public configuration, integrity/cleanup limits and ADR-0062 pointers | S15–S16 | 200 |

S1–S4 provide reusable resource/format types, not permission for ADR-0070 to publish partially written spill runs;
any protocol path actually reading/writing temporary state also needs S5–S7. Query/source code can be developed
against these interfaces, but spill cannot be advertised until its implementation and acceptance tests exist.

## Open questions for the owner

No additional owner-only decision is needed to record this proposed native filesystem contract. The default
numbers require S16's engineering measurements and review; they are not presented as another owner ruling.
Non-filesystem execution needs an equivalent writable, verified spill backend before offering this query contract;
there is no hidden browser/WASM mode that reverts to unbounded memory or caps-and-fail behavior.
