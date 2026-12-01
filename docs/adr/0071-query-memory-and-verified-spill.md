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

## D1 — Capacity-aware defaults, reservations and scope

A query gets a managed-memory grant and finite disk/file quotas **without caller configuration**. Exceeding the
managed-memory high-water mark triggers spill, not immediate resource exhaustion. Callers may override limits
explicitly; no heuristic sizes them from host core count or silently raises a cap. Defaults are declared,
versioned query configuration. A token/plan records the effective configuration; the answer cannot depend on it.

| Setting | Proposed initial default | Basis / measurement status |
|---|---|---|
| Managed workspace per statement | Up to 256 MiB; formula below | Engineering starting value; unmeasured |
| Spill trigger | At most 75%; reserve-aware below | Leaves merge workspace; unmeasured |
| Executor managed pool | Up to 1 GiB; effective-memory bounded | Engineering ceiling; unmeasured |
| Committed source-cache ceiling | 256 MiB within executor pool | Evictable before query admission; unmeasured |
| Concurrent admitted grants per executor | 4 | Finite aggregate admission; unmeasured |
| Live spill bytes per statement | 8 GiB | Finite disk use including merge peaks; unmeasured |
| Spill-root aggregate bytes across processes | 32 GiB | Four default disk quotas; unmeasured |
| Live spill files per statement | 64 | Includes unfinished outputs; unmeasured |
| Maximum merge fan-in | 16 | Limits simultaneous input buffers; unmeasured |
| IPC plaintext chunk maximum | 1 MiB | Tag/proof overhead reserved separately; unmeasured |

These numbers are **provisional engineering defaults awaiting measurement**, not benchmark results or
owner-selected budgets. They are concrete placeholders pending S16: the implementation supplies them by default
and exposes overrides. Before accepting them for release, S16 measures a fixed corpus of small rows, wide strings,
embeddings, skewed keys, graph
cycles and joins on reference storage. Record peak charged memory, anonymous RSS separately, spill bytes/peak disk,
file counts, throughput and cancellation/cleanup time. Keep correctness gates deterministic; timings are reported,
not silently turned into acceptance thresholds. Any numeric change is reviewed with those results and updates
these public defaults. Never claim a measured crossover point or fit to a particular kit workload before that run.

**Effective memory limit.** On Linux, map `/proc/self/cgroup` through `/proc/self/mountinfo` and inspect
`memory.max` and `memory.current` at the current cgroup v2 and every visible ancestor, not just host RAM. Include
finite address-space limits and host available memory. If ancestry/limits cannot be established, require a
supervisor-supplied effective limit and usage probe or refuse `MemoryLimitUnavailable`; never silently treat an
unknown pod limit as unlimited. Supported native platforms have defaults below, without caller caps. See the
[kernel cgroup-v2 contract](https://docs.kernel.org/admin-guide/cgroup-v2.html).

For cgroup v1, resolve the memory-controller mount and membership through the same proc files. Read
`memory.limit_in_bytes` and `memory.usage_in_bytes` through applicable ancestors and cross-check
`memory.stat`'s `hierarchical_memory_limit`; unlimited/sentinel values are bounded by host physical memory.
Do not count memory+swap as available RAM. Without a memory controller, use native host physical memory and
`/proc/meminfo` MemAvailable, still intersecting finite process address-space limits and current virtual usage.
The [v1 memory contract](https://docs.kernel.org/admin-guide/cgroup-v1/memory.html) defines these counters.

On macOS use `sysctlbyname("hw.memsize")` for physical L and `host_statistics64(HOST_VM_INFO64)` with `host_page_size`
for conservative free-plus-inactive page headroom; do not double-count overlapping speculative or purgeable pages.
Intersect finite process limits with current task virtual usage. These are the native defaults, not a platform-name
refusal. See Apple's [physical-memory
selector](https://github.com/apple-oss-distributions/xnu/blob/main/libkern/libkern/sysctl.h) and [host statistics
definitions](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/mach/host_info.h). Only genuinely
unavailable/inconsistent probes require supervised bounds or `MemoryLimitUnavailable`.

At executor startup, let L be the smallest effective hard limit, H the minimum currently available headroom
across those constraints, and R = max(64 MiB, L/8) reserved for baseline/unmanaged growth. Set managed pool
M = min(1 GiB, floor((H - R)/2)) and default grant G = min(256 MiB, floor(M/4)), rounded down to 4 KiB.
Require M >= 64 MiB and G >= 16 MiB, plus each operator's minimum working buffers, or refuse admission before
reading data. The fractions/minima are provisional engineering choices, not measured safe-RSS thresholds.
Before each grant/reservation, recheck ancestor usage against outstanding granted-but-not-resident bytes and
R; refuse `MemoryAdmissionUnavailable` if it cannot fit. Explicit larger overrides must pass the same check.
A smaller pod therefore gets smaller grants and earlier spill, or an early refusal, not a fixed 1 GiB promise.
Limit decreases stop new admissions and request release/spill of eligible state; unrelated processes or abrupt
limit reductions can still cause an OS OOM before userspace reacts. The managed contract is not an OOM guarantee.

**Partitions and threads.** Reuse `tessera_core::threads::budget()` in `tessera-core/src/threads.rs` as T, including
its `TESSERA_MAX_THREADS` parsing/caching/clamping contract. The query executor shares T CPU-work permits across
DataFusion partitions, scan decoding and merge tasks; it never creates T merge workers per partition. Choose
P <= min(T, ADR-0062's partition cap, scan units) such that minimum partition/merge reservations fit G. After
reserving shared query and merge/I/O workspace, partitions divide the remaining grant; the sum of their grants,
shared state and **all** per-worker cursor/verification/decode buffers must be <= G. Fan-in <=16 and concurrent
merges are also limited by that reserved workspace. Reduce P/fan-in before execution if needed; if even one
partition and a two-way merge cannot fit, refuse the configuration. No thread receives another full G.

The scheduler releases CPU permits before waiting on source I/O, channels or another task, and grants minimum
merge-progress buffers before starting work. Queued tasks own no speculative buffers. ADR-0062's producer,
fill/I/O and control threads are counted separately in metrics; their CPU work must obey the shared permits.
This bounds runnable query work by T, not all OS threads in the embedding process. S2/S13 must wire both the
scan backend and DataFusion into this budget; setting DataFusion's target partition count alone is insufficient.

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
batch allocations. The state trigger is min(75% of G, G minus required workspace): it moves earlier when
verification/decryption/merge reserves exceed 25%. New state never borrows that progress reserve. Flush sorted runs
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

An explicit `spill_root` is validated exactly and never redirected. Without one, apply this **declared selection
policy** before reading data: try `$XDG_CACHE_HOME/tessera/spill` (or `$HOME/.cache/tessera/spill`), then
`$SLURM_TMPDIR/tessera-spill-<uid>`, `$TMPDIR/tessera-spill-<uid>`, then `/var/tmp/tessera-spill-<uid>`. Unset
candidates are skipped. Validate the nearest existing parent before creation and revalidate the opened root descriptor
afterwards. On Linux use `fstatfs` plus the mount ID/type from mountinfo; NFS (`NFS_SUPER_MAGIC`, including NFSv4),
other network filesystems, tmpfs/ramfs and unknown/unverified backing stores are ineligible. The native allowlist is
local ext4/XFS/Btrfs on Linux and local APFS/HFS+ on macOS, with coherent locks; macOS validates `fstatfs` type and
local-mount flags. Other filesystems/platforms need a verified backend. Overlay mounts require verifying their backing
filesystem, not trusting the overlay name. Filesystem type detection follows
[fstatfs(2)](https://man7.org/linux/man-pages/man2/statfs.2.html).

Select the first eligible writable disk-backed private root. Record the selected path and rejected-candidate
reasons in the plan/EXPLAIN and startup diagnostics; this is explicit environment selection, not an I/O-error
retry. An NFS home can therefore use scheduler-provided local scratch without caller flags. Never switch an
active job to another volume after quota, integrity or I/O failure. Create with mode 0700 or return
`SpillUnavailable` if no candidate qualifies. Read-only repositories work because roots are outside them;
a machine with no writable verified spill backend refuses this contract at admission.

One randomly named job directory per statement has mode 0700 and a stable `job.lock`; data files have mode 0600.
Use descriptor-relative opens with no-follow/exclusive creation inside it, refuse nonregular files, and never
include keys, column values or source paths in filenames. Public job metadata contains only random job/run IDs,
owner, format/encryption mode and quota lengths. Cut/config/schema context is protected as D2a requires. Local lock
coherence is required, as for ADR-0069. Sharing a spill root over an
unsupported network filesystem is refused; it does not inherit repository fencing from #288.

The root's stable manager lock serializes directory creation, live disk reservations and orphan discovery across
processes. Each live job holds an exclusive OS `job.lock` independently of the coordinator/repository locks.
Creation holds the manager lock until the job directory, job lock and recognizable metadata are initialized;
cleanup holds it while classifying an interrupted initialization, so it cannot race a live unregistered job.
Directory ownership, reserved job-name grammar, expected file grammar and no-follow traversal are checked before
removal; unknown/foreign/symlinked entries cause a cleanup report, never recursive deletion outside owned jobs.
**Lock order.** A statement retains its repository shared `gc.lock` lease throughout execution and **may** take
the spill-manager lock underneath it. Never acquire a repository lock (coordinator fence, writer lock or GC
lease) while holding the spill-manager lock. Never acquire the manager while holding the repository writer
lock. ADR-0070 prepares reservations/runs before its writer section and reads only already reserved handles
inside it. Release manager critical sections before any repository operation or source cleanup that needs one.

The blocking order for query work is shared GC lease -> spill manager; commit preparation uses the same order
and releases manager before writer acquisition. GC holds writer and only **tries** exclusive GC, never waiting
on a shared holder; it never takes the spill manager. Thus a reader waiting on manager cannot be waiting on a
writer that waits on that reader, and a manager holder has no edge back to a repository lock. A live job's
job-lock can precede manager for quota updates, but cleanup under manager only tries job-lock nonblockingly;
creation takes a new, unique job-lock without waiting. This closes that cycle too. I/O latency remains a cost,
not hidden asynchronous work or a claimed timeout bound.

Reserve bytes before writes, including unfinished runs, proof/index metadata, merged outputs **and their still
live inputs**, as well as unlinked files still open by tasks. A merge may temporarily need both input and output
space; 8 GiB is not an 8 GiB input-size promise. A file remains counted until all fds/mappings close. Root-wide
reservations are updated under the manager lock, released before payload writes/encryption; on crash, reconstruct
live reservations from recognizable job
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

### D2a — Schema-bound confidentiality and backup exposure

Pin classification to [ADR-0040 §1](0040-data-protection-and-confidentiality.md)'s `FieldSpec.sensitivity` and
the admitted table/column sensitivity declarations. The policy is part of query configuration, not an unnamed
external PHI gate. Propagate the maximum tier of **all** fields used, including predicates, joins, keys, order,
graph edges and aggregates, into derived state. A count or score can disclose a sensitive selection too. There
is no implicit downgrade by projection/aggregation. An unclassified source, no matching FieldSpec/column contract
or a UDF with unknown classification flow is `unknown`, treated as `identifying` for spill purposes. This
never causes an admission refusal, including for generic ingest or caller deltas with no field definitions.
Explicit registered tiers remain binding. An omitted serialized tier is `unknown` for spill even though the
legacy serde `Sensitivity` default is Public: preserve declaration presence from the authenticated source schema
before applying serde defaults. Programmatic schemas likewise need explicit classification provenance to permit
plaintext. Missing/uncertain provenance encrypts; do not infer Public from a default or infer PHI from field names.
This changes spill policy, not the core enum, existing sealed bytes or schema migration rules.

| Effective tier for the job | Spill policy |
|---|---|
| `public` | Plaintext permitted under private-directory/file permissions |
| `coded` | Plaintext permitted; ADR-0040's vocabulary classification must actually be declared |
| `sensitive` | All job values and logical schema/context metadata encrypted with a fresh in-memory job key |
| `identifying` | Same mandatory encryption; plaintext is never permitted, even for individual runs |
| `unknown` / unresolved / omitted | Encrypted exactly like `identifying`; no classification admission refusal |

If any dependency is sensitive/identifying/unknown, encrypt the entire job from its first run, including derived
keys/statistics and logical headers or value-bearing indexes. Do not write a public run first and upgrade later.
Operators/UDFs lacking a proved tier propagation contract propagate unknown and use encryption. Classification
alone never refuses an in-memory or spilling query; de-identification needs explicitly classified input.

Use an audited XChaCha20-Poly1305 AEAD implementation, separate from product age envelopes. Generate one 256-bit
job key and a random 128-bit nonce prefix from the OS CSPRNG; each encrypted chunk uses that prefix plus a unique
checked 64-bit counter, shared across **all encrypted** run/header/metadata chunks of that job. No nonce/key reuse;
counter overflow or RNG failure fails the job. Associated data binds format, random job/run IDs, chunk kind,
ordinal and length. Persist only ciphertext, nonces/tags and non-sensitive routing/length/proof metadata. The canonical
logical header (cut/config/schema binding) is encrypted too. Only ordinal/offset/length information and hashes
of ciphertext may remain in a public proof index/footer; any index containing values or field names is an
encrypted data chunk. Public proofs expose no hash of identifying plaintext. See the
[AEAD
construction](https://doc.libsodium.org/secret-key_cryptography/aead/chacha20-poly1305/xchacha20-poly1305_construction).

The key lives only in an accounted, locked, non-dumpable memory allocation; disable core dumps for the encrypted
executor, avoid key copies/fork/exec inheritance, and zeroize it after all workers stop on completion, error or
cancellation. Failure to lock/protect key memory returns `EncryptedSpillUnavailable`, never plaintext fallback.
On Linux, `PR_SET_DUMPABLE=0` and `RLIMIT_CORE=0` affect the entire executor OS process, including an embedding
Python host: core dumps and ordinary debugger/ptrace attachment are disabled. Do not restore dumpability when
one query ends while other keys may live; these settings persist until process exit. macOS uses locked key
pages and process-wide `RLIMIT_CORE=0`, without Linux prctl. An application requiring host core/debug access
must place the executor in a separate process itself; this design adds no implicit fork or key transport.
The key is never written to job metadata, logs, checkpoints, backups or a recovery key store. Process exit loses
it; crash cleanup does not decrypt or resume orphan runs. Privileged host memory snapshots/hibernation and
plaintext application/scan memory are outside this spill-at-rest guarantee and need host-level protection.

The default home-cache root **may be included in backups**; neither 0700/0600 nor deletion removes backup copies.
Public/coded plaintext can survive there after job cleanup. Protected-job backups contain ciphertext plus sizes,
file counts, nonces and timing evidence; the in-memory-only key is not backed up by this protocol. Do not claim
secure erasure or hide this metadata exposure. Local scratch selection is not proof of backup exclusion either.
A policy forbidding even those metadata disclosures refuses this backend. S4 owns AEAD/key handling and S15 tests
backup copies and refusal paths; adding a direct crypto dependency also requires ADR-0057's feature-snapshot gate.

## D3 — BLAKE3-verified immutable runs

Use a private, versioned, uncompressed Arrow IPC run encoding for temporary batches; it adds no sealed format.
A run consists of a canonical header, bounded encoded frames, an authenticated frame index and a footer. The
header binds the job nonce, cut digest, operator/config digest, schema hash, run ID and encoding version. An IPC
message may span several frames; each chunk is verified before entering the decoder. Bound any message assembly
and decoded batch with reservations, not the frame-size target: a value larger than one frame is allowed if it
fits the grant. A truly indivisible value larger than the grant follows D1's error. Unsupported types refuse
before a run is published.

For each frame, compute a domain-separated BLAKE3 leaf over header commitment, frame ordinal, encoded length
and exact stored bytes (ciphertext plus AEAD tag for encrypted jobs). Bind the encrypted logical header through
its ciphertext commitment; only minimal random IDs, lengths and nonces are public. The 1 MiB cap applies to
plaintext/IPC chunks; AEAD tags, framing and proofs have separately reserved memory/disk overhead. Build a Merkle
tree of leaves
and store its proof index in the run. Finalize an
in-memory `RunDescriptor` binding header commitment, tree root, frame count, exact file length and index/footer
layout, including header/footer commitments. Its root and bounded descriptor are retained in trusted managed
memory; checksums stored only beside
the payload would let a swapped file certify itself. At most the file-count quota of descriptors is resident;
large per-frame indexes stay on disk and are authenticated against those roots. Build tree levels on disk with
a bounded streaming hash stack; tree construction cannot allocate one in-memory entry per frame.

A run is published to its operator only after all writes and footer completion succeed and its writable handle
closes. It is immutable thereafter. Fsync is not required for query-local scratch: a crash aborts, rather than
resumes, the query. Failure to complete a run discards it and fails the query; no partially written run becomes
input. For an orderly read:

1. Check file length and public envelope/index/footer layout against the retained descriptor before opening
   its cursor. Verify the stored logical header against its retained BLAKE3 commitment; for an encrypted header,
   authenticate/decrypt it before comparing schema, cut and operator. Footer/routing fields are checked against
   descriptor commitments; public proof paths contain only ciphertext hashes/offsets. Reject truncation,
   trailing bytes or a wrong context/ordinal/version. A value-bearing index is verified as a data chunk below.
2. Read one frame and its proof into reserved buffers. Verify the BLAKE3 leaf and Merkle path against the retained
   descriptor **before** decryption/Arrow decoding or returning any row. For encrypted chunks, verify AEAD
   authentication next, then pass the same verified/decrypted buffers to the decoder. Authentication mismatch
   fails the query exactly like a BLAKE3 mismatch. Use those buffers for decoding,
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

### D4a — Exact float aggregate state, independent of partitions

Replace the supported SQL float `SUM`/`AVG` accumulators in **both** memory and spill paths with a signed exact
superaccumulator. Interpret every finite binary64 value as an integer multiple of 2^-1074, add those integers
without intermediate rounding, and keep a checked u64 non-NULL count. A fixed 2176-bit signed state (34 u64
limbs) covers the sum of at most u64::MAX finite binary64 inputs: each magnitude is <2^2098 units, so their
sum is <2^2162 units. Smaller IEEE types promote exactly into that state. Exceeding the count limit is a typed
error, never wrapping. Spill/exchange stores canonical **unrounded** limbs/count/flags, and merges by exact
integer addition plus flag union. It never stores rounded partial floating sums or averages. See
[Neal's exact-summation construction](https://arxiv.org/abs/1505.05571).

At finalization, SUM rounds the exact sum once to the planner-resolved Float32/Float64 result type, ties to even;
AVG rounds the exact rational sum/count once, rather than averaging partition averages. NULLs do not count;
empty/all-NULL input returns NULL. Any NaN, or both signs of infinity, yields a canonical quiet NaN; one sign
of infinity yields that infinity. Exact zero yields +0, including all -0 input. Finite result overflow rounds
to the corresponding infinity. These are declared provider semantics, applied equally without spill. Integer
SUM uses the exact state too, with a single final result-range check rather than order-dependent partial
overflow. FILTER/DISTINCT are applied with the same SQL equality/null semantics before updating that state.

Float MIN/MAX also use an explicit deterministic adapter in both paths. Canonicalize every NaN sign/payload
and signaling form to the positive quiet NaN (Float32 0x7fc00000, Float64 0x7ff8000000000000), then compare by
IEEE total order: -infinity < finite negatives < -0 < +0 < finite positives < +infinity < canonical NaN.
Ignore NULL; empty/all-NULL returns NULL. Thus MIN selects a number before NaN, MAX selects NaN if present,
and the two zero signs select -0 for MIN and +0 for MAX when both occur. Store winner bits plus a presence flag;
merge uses the identical comparator, making the state associative/commutative. Charge and serialize that state
without invoking a native DataFusion floating selector. Test NaN payload/sign variants, infinities, both zero
signs and NULL across no-spill/forced-spill and 1/2/8 partitions.

S13 installs the query contract through the session-registration helper and validates final physical plans,
including grouped and window variants. All supported Tessera SQL entry points use that gate; registration into
an external DataFusion session without the contract is refused before scanning, rather than silently promising
host-native aggregates are deterministic. S13 replaces/rejects native aggregate plans accordingly:
no default float SUM/AVG/MIN/MAX partial reducer is allowed to escape through a different physical plan. Other floating
aggregates/UDAFs need an explicitly deterministic adapter or refuse at admission in every budget mode. The
2176-bit state, counts, flags and merge buffers are charged and inherit input sensitivity. This adds CPU/state
cost per group; no performance number is claimed. Conformance uses `[1e16, 1, -1e16]` (SUM 1, AVG rounded 1/3),
NULLs, subnormals, +/-infinity, NaN, signed zero and overflow, across no-spill/forced-spill and 1/2/8 partitions.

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
unlimited-memory/disk promise. No spill performance numbers have been measured for this proposal. The root manager
serializes reservation
extensions across processes even though payload I/O is outside the lock. S16 must measure acquisition count,
wait/hold time, throughput and bytes per reservation at 1/2/4 competing processes and several frame/write sizes,
separately from crypto/hash/merge time. Do not describe that path as contention-free or claim a measured cost.

| Alternative | Decision and reason |
|---|---|
| Defaults plus verified external algorithms | Chosen per owner, 2026-12-01; bounded working state and exact results |
| Mandatory caller caps with fail-on-full map | Rejected by owner, 2026-12-01; no usable default or spill behavior |
| Unbounded maps / host-sized budgets | Rejected; data/core count can drive process memory without a declared bound |
| Default DataFusion spill without integration | Rejected; advisory accounting and no anchored BLAKE3 contract |
| Checksums only inside each mutable spill file | Rejected; a swapped file can self-certify without a live root |
| Hash whole run, reread unchecked bytes | Rejected; a second read can differ after verification |
| Trust same-user scratch without hashing | Rejected; storage corruption still changes answers |
| Unchecked repository tmp / network home / tmpfs spill | Rejected; unsafe ownership, locks or RAM pressure |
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
| Stable numeric result | Ties, scores and corpus stats agree across budgets/run boundaries/partitions |
| Plain float aggregates | SUM/AVG exact oracle, memory/spill, 1/2/8 partitions; special values and cancellation |
| Spill lock order | Shared GC -> manager allowed; no manager -> repository edges; writer/gc overlap completes |
| Sensitivity/backup | Explicit public/coded clear; protected/unknown/omitted tiers AEAD; backups contain no keys |
| Memory limits | Small/nested cgroups reduce grants or refuse before data; unresolved limits never use host RAM |
| Thread/partition split | Sum reservations <=G and runnable CPU permits <=T at TESSERA_MAX_THREADS=1/2/8 |
| HPC root selection | NFS home selects validated local scheduler/tmp scratch; explicit NFS and tmpfs refuse |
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

Generic-ingest and caller-delta fixtures omit field definitions/classifications and run both a fitting query
and forced spill without caller caps. Both succeed with identical rows; every spill is encrypted. A legacy schema
with `patient_id` but no serialized tier also encrypts despite serde's Public default. Explicit Public/Coded is
tested separately. Inject missing declaration provenance and unknown UDF flow: encrypted, never classification
refusal. Genuine key-lock/crypto failures still return `EncryptedSpillUnavailable`, never plaintext fallback.
Native-platform fixtures exercise cgroup-v1 ancestor limits, unlimited host defaults and macOS physical/available
probes with the same pool fractions; absent probes are distinguished from an unsupported platform shortcut.
Embedding-host tests observe the documented process-wide core/debug setting until exit and key cleanup.

## Ordered implementation sub-issues (list only; do not file)

All are under #944; each step is one commit with at most 400 changed lines including tests and docs, reviewed per
commit and split further if needed. S1–S7 form one PR reviewed per commit so no unchecked spill backend ships.
The provider enables spill only after the operators it supports have conformance coverage through S15.

| Step | Change | Depends on | Line cap |
|---|---|---|---|
| S1 | Native v1/v2/macOS defaults, admission probes and metrics schema | ADR-0062 scan budgets | 400 |
| S2 | Shared thread/partition grants, Arrow accounting and merge reserves | S1 | 400 |
| S3 | Local-root selection, lock order and cross-process quota reservations | S2 | 400 |
| S4 | Tier presence/provenance, AEAD key contract and anchored proofs | S2–S3 | 400 |
| S5 | Bounded verified run writer/reader, publication and corruption tests | S4 | 400 |
| S6 | External sort runs and bounded merge primitive | S5 | 400 |
| S7 | Completion/cancellation/orphan cleanup and creation-crash tests | S3, S5–S6 | 400 |
| S8 | Newest-per-key external resolver, shadow keys and base anti-join | S6–S7; ADR-0069 steps 6–8 | 400 |
| S9 | Graph frontier/visited external operators and canonical node order | S8; #776 | 400 |
| S10 | Exact ranking spill adapter and deterministic score ordering | S8; #769 | 350 |
| S11 | BM25 external statistics and fixed reduction-order tests | S8; #775 | 400 |
| S12 | Committed-source/catalog metadata eviction to same-cut durable ranges | S6–S7; ADR-0070 P8–P9 | 350 |
| S13 | DataFusion verified spill and SUM/AVG/MIN/MAX adapters | S6–S8; ADR-0069 step 10 | 400 |
| S14 | Forced-spill hybrid/replay oracle and budget/run-boundary matrix | S9–S13 | 400 |
| S15 | Multi-process quota, cancellation, crash and read-only conformance | S7, S14 | 400 |
| S16 | Reference defaults plus manager/AEAD/aggregate contention measurements | S15 | 350 |
| S17 | Public configuration, integrity/cleanup limits and ADR-0062 pointers | S15–S16 | 200 |

S1–S4 provide reusable resource/format types, not permission for ADR-0070 to publish partially written spill runs;
any protocol path actually reading/writing temporary state also needs S5–S7. Query/source code can be developed
against these interfaces, but spill cannot be advertised until its implementation and acceptance tests exist.

## Open questions for the owner

No additional owner-only decision is needed to record this proposed native filesystem contract. The default
numbers require S16's engineering measurements and review; they are not presented as another owner ruling.
Non-filesystem execution needs an equivalent writable, verified spill backend before offering this query contract;
there is no hidden browser/WASM mode that reverts to unbounded memory or caps-and-fail behavior.
