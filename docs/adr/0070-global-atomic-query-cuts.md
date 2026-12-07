# ADR-0070 — Global atomic cuts for keyed collection queries

Status: **Accepted** (2026-12-06). Companion to [ADR-0069](0069-keyed-collection-provider.md), under
[#944](https://github.com/vig-os/tessera/issues/944). The owner's **global atomic cut** requirement is binding
(2026-12-01); this accepted protocol implements it. Extends ADR-0067's repository ref CAS and ADR-0069 D1's
GC lease. Coordinates #905's commit record, #910's snapshots and #781's sealed generations. Design only.

## Context and boundaries

Independently sampling writers' watermarks can produce a combination that never existed. A transaction changing
a document's blocks and edges must be visible to a join in both collections or neither. Even single-collection
transactions need a common publication order: a query admitted after a successful write must include that write.
A lease that prevents gc does not provide either property.

**One repository is one commit domain.** Every independent writer and every queried collection in it participates
in the protocol below. Separate processes may prepare concurrently; publication is serialized by one Tessera
coordinator. A statement has one domain and one atomic cut, never a vector of independently admitted cuts.
Cross-domain queries and commits return `DifferentCommitDomains` before execution or preparation, including
joins, subqueries, table functions and multi-collection mutations. No journal append, ref change or partial
result is allowed. Resolve the complete read/write set and validate its authority before acquiring a cut or
registering/preparing a request; copied UUIDs do not establish shared authority. Cross-repository atomicity is
out of scope and deferred to the distributed path #288 (owner decision, 2026-12-06).

The domain orders publication; it does not merge row contents, invent branches, change #781's operation semantics
or replace ADR-0067's sealed version/history DAG. Global snapshot consistency is not an implicit promise of
serializable arbitrary application read-modify-write code. Callers declare CAS/preconditions on the versions or
keys they read if their writes depend on them; unrepresented predicates receive no phantom protection.

## D1 — One authority and one durable publication order

A local coordinator holds an exclusive OS `flock` on a stable `coordinator.lock` for its entire incarnation.
Fence acquisition is nonblocking: a live coordinator or frozen reader returns `CoordinatorBusy`; a starting
writer never queues on `flock` or relies on its fairness. A client discovering a live endpoint connects to it
instead of starting a second publisher. The service also takes ADR-0067's existing exclusive writer lock for each
publication, checkpoint, pin change or gc call.
A second coordinator cannot start while that fence is held. No PID, timeout or lease-renewal guess can steal it.
The service owns Tessera's durable reader and its immutable committed-memory views (#905, ADR-0069).

A client's short shared fence probe can also make a simultaneous startup return `CoordinatorBusy`. Startup
makes one nonblocking attempt, with no automatic SDK retry. The client releases its probe promptly; the caller
may explicitly rediscover and retry startup. No bounded startup time or flock fairness is promised. Test holding
a probe through startup, observing busy, releasing it, and observing success only on an explicit second call.

All public mutation APIs for domain lineages, including `commit_collection`, `set_ref`, import, forget and flush,
route through this authority. Direct local implementations use the same code under the same fence; clients in
other processes submit requests over a permission-checked local transport. Opening the domain for standalone
writes while its coordinator is live is refused. Existing writer-lock serialization alone is insufficient:
clients must also agree on which committed prefix is published. The fence prevents a restarted process from
publishing from stale memory. The coordinator revalidates layout and durable head after acquiring both locks. The
fence file is never
replaced/unlinked during repository use. Admission resolves all source locations through that one authority;
a matching UUID from a copied directory is not sufficient to combine two coordinators. A copy is a frozen
export, not a second writable publisher; importing into a fresh repository creates a new domain.

**Rendezvous.** Layout 4 records a stable repository UUID, `coordinator.lock`, `gc.intent` and an atomically
published `endpoint` descriptor containing UUID, UID/PID, incarnation nonce and Unix socket address. Use
`$XDG_RUNTIME_DIR/tessera/<short-repo-id>-<incarnation>.sock` in a validated private per-UID directory;
if XDG_RUNTIME_DIR is unset, try the private `/run/user/<uid>/tessera` directory, otherwise require `runtime_dir`.
An overlong address or unsafe/missing runtime parent refuses startup; use a shorter configured runtime path.
The endpoint descriptor is not authority by itself. Clients first probe the stable fence with a nonblocking
shared acquisition: success means no live exclusive publisher, so release it and reject that live endpoint.
If the fence is exclusively held, handshake checks peer credentials and UUID/incarnation against the descriptor,
then rereads the descriptor and rejects a change. The server serves only while owning the exclusive fence and
closes its listener before releasing it. A connection failure/mismatch is `CutUnavailable`, not a reason to
start an unfenced publisher. Only a process that acquired the exclusive fence may replace a stale descriptor;
it validates ownership and uses a new incarnation-specific socket, never deletes a live peer's endpoint.
PID reuse alone proves nothing. Frozen mode ignores stale socket metadata and verifies its shared fence and
clean export descriptor. A writer starting against frozen readers refuses `CoordinatorBusy`, never waits.

The commit authority is **one #905 journal for the domain**, not one independent commit point per collection.
A transaction has one ID and one record containing all its collection operations, declared key/schema identities,
expected versions/preconditions and caller receipt. It has a monotonically increasing domain commit sequence C.
One durable record means one visible transaction, even across writer groups. Concurrent preparation is allowed;
CAS evaluation and sequence assignment occur only in the fenced publication section.

The journal's row encoding is #905's responsibility; this ADR requires atomic framing, coverage and publication,
not a second row store or a second sealed encoding. A small row commit includes its changed rows in the one
record and needs **one journal sync**, not one sync per participating collection. A sealed-object publication
still requires its referenced objects to be durable before that record. The existing repository's multiple
object/directory syncs are not counted away or claimed to meet #905's latency/rate budget.

## D2 — Ref CAS is checked against the authoritative domain state

This requires **repository layout 4**, building on ADR-0069's proposed layout 3 lease. It adds stable
`coordinator.lock`, a domain identity/configuration record, a journal directory, and a checkpoint pointer.
Typed user pins retain ADR-0067's `refs/pins/` namespace and record grammar; no statement names are reserved.
Layout 3 must not be offered as a working global-cut provider: a combined implementation may ship layout 4
directly once its lease and protocol steps pass. Earlier layouts are refused, with no migration verb.

For layout 4, the authoritative lineage map is a verified immutable checkpoint **plus the valid committed
journal prefix**, not a collection of independently replaceable ref files. This explicitly extends ADR-0067 D1:
`refs/lineages/` typed records are checkpoint projections for inspection/export, never an alternate live read path.
Library `read_ref`, CAS, history entry-point resolution and query admission use the authoritative map. A mismatch
in a checkpoint projection is reported and rebuilt by writable recovery; it is never selected instead of the map.
A raw file reader is outside the layout-4 API contract. Pins remain separately durable gc roots, not journal caches.

For every mutation, under the writer lock, compare **all** expected typed targets with the newest domain state.
Keep ADR-0067's `RefMoved`, object-kind, lineage-id, `supersedes`, member closure and new-members-in-one-call rules.
A failed comparison or key precondition refuses the whole transaction before a record is committed. No partial
ref advance or receipt is published. Product and collection targets keep their existing manifest hashes.
The domain record changes which targets become visible together; it is not an extra version edge or sealed history.

A row commit can advance a collection's logical revision while its sealed `current` target remains unchanged.
Distinguish `sealed_manifest_hash` from `logical_revision = (domain, last_row_commit_C)` in the API. Row preconditions
compare logical revisions (or #905's explicit key revision); a physical ref CAS compares the sealed target and
its expected logical coverage. A compactor cannot publish against a matching sealed hash while overlooking
newly committed suffix rows. No bare manifest hash is advertised as the revision of unsealed state.

## D3 — Publication state machine and read linearization

Before preparation, register the client request ID and payload digest in the publication sequencer's in-flight table;
reject conflicting contents and a second outstanding request for that client. Preparing/ready requests remain
abortable by D3a. Before taking the writer lock, prepare immutable input handles, spill runs, update-path slots and
I/O buffers against a sampled catalog under the coordinator fence and a shared GC lease. Workspace/quota reservation
and new scratch writes happen here, outside the writer lock. A proposal records its expected catalog/revisions;
publication rechecks them rather than silently retrying if preparation became stale. Only the one publication
sequencer assigns C. No publication section may acquire a spill-manager lock, create a spill run or wait for a memory
grant. Required source/run reads use already reserved verified handles/buffers; their latency is part of commit cost.
Cleanup and metadata-cache eviction occur after releasing the writer lock.

After preparation, acquire the publication sequencer before the repository writer lock (never the reverse),
under the coordinator fence:

1. Under the publication sequencer, check that the request has not been aborted, then validate the transaction
   against the latest committed map and key revisions. Hold the sequencer through append/sync and catalog publication.
   Allocate C = previous C + 1
   with checked overflow. A transaction ID is a durably registered client identity plus its next monotone request
   number. The domain retains each client's high-water number even after #906 expires detailed outcomes; identities
   are not reused. Requests at/below that number return the recorded outcome or `OutcomeExpired`, never apply twice.
   Different contents under a retained ID refuse. One outstanding request per client keeps gap handling explicit;
   independent clients still prepare concurrently. Receipt lookup settles uncertainty, not automatic retries.
2. Prepare and verify new sealed objects, if any, durably and in dependency order as ADR-0067 requires. Tentative
   journal payloads that have not reached publication are not readable committed state. The writer lock excludes
   gc between preparing new members and making them reachable.
3. Append one complete framed transaction to the domain journal, then sync the journal. This is the **commit
   point**. Publication does not add a durable mutable-head write per row commit. Object preparations are not a
   second commit point. The record includes expected/updated lineage states and all changed rows/receipt.
   Any append or sync error returns **`CommitOutcomeUnknown { client_id, request_number, phase }`**, never an
   ordinary rejected/failed transaction. Best-effort delivery can itself fail; disconnect with an unacknowledged
   request has the same unknown status. Stop admissions/publications and **exit the coordinator OS process**;
   no in-process restart or second fsync is permitted. Embedded domain mode must use an isolated coordinator
   process, or make the host's fatal-exit contract explicit. A partial tail must never gain later transactions.
   The client retains its stable request ID, payload digest and pending operation until resolution; cross-process
   resume requires caller-supplied recoverable IDs (for example from an existing Tessera workspace/receipt).
   This adds no second durable row outbox or per-commit client fsync. Lost pending identity is a refusal to
   automatically reissue, not permission to invent a new ID. The client cannot advance request 7 to request 8
   for the same operation while 7 is unresolved. After fresh recovery it must look up 7: committed
   means do not repeat; a terminal `NotCommitted(Aborted)` consumes 7 and permits an explicit new request 8
   for that intent; unavailable or expired remains unresolved for reissue purposes. ID 7 is never reused.
   The library enforces this one-outstanding-request state.
4. Finish the prepared immutable post-transaction catalog and memory-source descriptors without new workspace
   reservations or spill writes; atomically swap the
   coordinator's published catalog pointer. Only a synced record can enter it. An allocation failure here leaves
   a committed transaction; return outcome-unknown and exit the incarnation for fresh recovery as above. Do not
   acknowledge a different outcome or let later transactions overtake it.
5. Acknowledge the transaction ID and C to the caller. A lost connection can leave its outcome unknown to that
   caller; lookup of its recorded ID settles it. A complete durable but unacknowledged transaction may exist
   after recovery. No acknowledged transaction may be dropped.

Admission first acquires the shared `gc.lock` lease (ADR-0069 D1), then asks `acquire_cut(read_set)` of the
coordinator. It atomically loads **one published catalog pointer**, selecting C and every requested collection's
state from that same catalog. This is the read linearization point. A read admitted after an acknowledged write
includes it; one concurrent with publication sees the complete old or new catalog. Unflushed memory sources and
the fragments of #910 must carry the same committed coverage. An unsynced batch or partially published transaction is
never eligible just because a writer has already appended bytes or updated its own memory.

Catalogs are persistent immutable maps: a publication path-copies changed entries rather than mutating a map
held by a reader. The coordinator must reserve memory for the update before the commit point or reserve its
replay path; it cannot rely on an unbounded map allocation after sync. Large catalogs use an indexed checkpoint
plus immutable journal ranges, with memory accounting/spill under ADR-0071. No per-commit full-map copy is promised.

The cut token binds domain identity, coordinator incarnation, C, checkpoint digest, journal-prefix commitment,
read-set descriptor digest and the source/configuration versions required to interpret it. Each collection entry
contains the sealed manifest, its folded-through commit position, immutable suffix ranges and logical revision.
Use unambiguous canonical metadata (ADR-0020's I-JSON/string-encoded wide integers) and BLAKE3 commitments.
Tokens are content-bound handles, not portable authorization credentials; local transport authorization remains
required. A token cannot be relabeled with another domain, schema, cut or read set. Unknown token versions refuse.

Every scan, lookup, cache and table function uses that token and its handles. Additional dependencies require a
new admission, not late ref resolution. Explicit historical versions are named immutable overrides within one
token and labelled as historical queries; mixing independently chosen historical versions is not represented as
a current global cut. Caller deltas remain private hypothetical changes **on top of** C, explicitly labelled by
ADR-0069 D5; they are not globally committed transactions or invisible updates to the published catalog.

If the authority is unavailable, recovering, cannot cover the whole read set, or cannot retain a requested source,
return `CutUnavailable` before executing. No degraded per-collection snapshot is offered. An already admitted
query may continue from fully retained local handles after the coordinator dies; a lazy operation requiring a
new unavailable handle fails the query, never switches to another incarnation's current state.

### D3a — Lookup resolution

Choose a sequenced durable abort rather than waiting indefinitely for a stalled preparation. Lookup is an
authorized client operation, serialized by the same publication sequencer as commit. A committed request returns
its outcome. For an absent, preparing or ready next request, lookup takes the writer lock and appends/syncs an
`Abort(client_id, request_number, payload_digest)` control record before answering `NotCommitted(Aborted)`.
The record consumes that client's request number, advances C and publishes the unchanged data map with its
updated outcome/high-water state before the answer. It changes no rows, refs, schemas or sealed history.
The lookup's digest must match any registered request. A delayed RPC or preparation worker for that ID can
never publish: the final sequencer check observes the abort. Its resources and GC lease remain charged until
that worker actually stops; an abort does not pretend to release live handles.

If commit already owns the sequencer, lookup waits for its terminal result; it cannot read an older published
outcome map and infer absence. Abort append/sync/publication errors take D3's outcome-unknown and process-exit
path, including fresh-inode recovery. If the authority or required locks/resources are unavailable, return
unknown/busy, never a negative result. Reserve abort-record/catalog workspace outside the writer lock and
recheck state under the sequencer. Drain admission restrictions apply to new abort preparations too.
After recovery, an absent request is settled by this same durable abort before a negative answer; merely missing
from replay is insufficient. Checkpoints retain abort outcomes and client high-water marks; after detailed outcome
expiry return `OutcomeExpired`, never a new negative answer or permission to reuse the ID. Lookup therefore has
metadata publication/sync cost, even though it never commits the client's rows. There is no automatic resubmit.

## D4 — Journal integrity, recovery and checkpoints

A record frame binds format version, domain ID, segment ID, C, previous-record digest, transaction ID,
record kind (transaction or abort), canonical metadata length, payload length and a BLAKE3 digest of
header/metadata/payload.

**Amended by ADR-0072 (2026-12-07; framing proposal).**
[ADR-0072 D3](0072-commit-log-journal.md#d3--proposed-adr-0070-p2-amendment-framing-bounds-and-byte-budget)
specifies the proposed compact P2 framing: domain/segment UUIDs are segment-descriptor and AEAD/header-digest
context, not repeated frame fields; the predecessor full record digest is folded into that context. M/P are
u32; a 16-byte header digest detects random corruption before length/EOF decisions. The full 256-bit record
chain, checkpoint/token commitments and XChaCha20-Poly1305 still provide cryptographic integrity.
**Accepted metadata exposure — owner confirmation requested at acceptance:** plaintext frame fields are magic,
version, record kind (Txn/Abort), reserved byte, C, client UUID, request number, M/P, header digest, nonce/tag
and full record digest. Public descriptor fields are version, domain/segment UUIDs, frame_version, key_id,
first_c and predecessor, plus descriptor hashes/inventory physical generations, closed lengths and ciphertext
commitments. Checkpoint/intent envelope key IDs, nonces/tags, stored lengths and ciphertext locators are also
public routing metadata. P2 must implement/test this hand-off before layout-4 release. ADR-0072 remains
Proposed: framing selection is owner-decided; this exposure list is a request for acceptance confirmation,
not an assertion that the owner already approved record-kind/client correlation.

Metadata declares complete collection coverage. Validate lengths against declared resource limits before allocation.
Record order is contiguous and hash chained; payload schemas and per-source born digests are checked before use. This
detects corruption and torn writes; it is not authentication against an authorized malicious writer. Each admitted
source range also carries its expected born digest inside the token-bound read-set descriptor (or a proof to its
root). Readers verify against that expected commitment before emitting rows; a checksum read from the same mutable
journal bytes is not a sufficient anchor. Recovery checks the full chain from the trusted checkpoint.

After a crash, acquire the exclusive coordinator fence and a shared GC lease; do not admit queries or other
mutation requests yet. Inspect the checkpoint/inventory under the writer lock, then release the writer lock
while verifying/replaying records, reserving workspace and producing any derived spill runs. The coordinator
fence and recovery gate exclude all other domain mutations, while the GC lease retains input bytes. Reacquire
the writer lock and revalidate that checkpoint/inventory before persisting recovery state and publishing; an
unexpected change refuses recovery. That final section uses only prepared buffers/handles, with no spill-manager
calls or new scratch writes. Replay complete valid records in order into one catalog, validating all
CAS/preconditions and member closure. Replay refuses a transaction frame for an already-consumed request number,
including one consumed by an earlier abort or transaction or by the checkpoint's client high-water mark.
This is corruption, not an idempotent skip: refuse recovery/admission, with no partial catalog published.
Checkpoint-covered records retained in the journal are boundary-checked rather than applied again; this rule
applies to frames being replayed after that boundary. A complete record surviving without an acknowledgment is
replayed as committed. A partial final frame is a torn tail and excluded; a complete frame with a bad digest, an
interior gap or a wrong domain is
corruption and refuses recovery. Never skip a bad transaction or publish half its collections.

Journal segments have an ordered inventory with an atomically published, synced pointer; directory listing
order is never the log order. Before the first append to a new segment, persist its header and directory entry,
then the inventory naming it as the active tail. Rotation persists the old segment's verified valid length and
terminal digest and the next segment's header before syncing the inventory pointer. Only then can the next
record be acknowledged. Unpublished segment files are orphan preparations, not commits. A crash before the
inventory switch replays the old active tail; one after uses the bounded old prefix and new active tail.
Only a genuinely partial final frame can be excluded when closing that prefix; complete corruption still refuses.

Journal segments are append-only; readers see only the verified byte ranges in their token. On restart rotate
to a new segment and record the valid length of the old one; do not truncate or overwrite bytes a live old-cut
reader may hold. For every unclean start, **re-copy** the verified candidate prefix, including the uncertain active
segment,
into fresh physical files/inodes; write all bytes, verify their commitments, sync the new files and containing
directories, then publish/sync a new inventory mapping the same logical segment IDs to those physical generations.
Only then may the recovered catalog be admitted or an unknown outcome resolved. Do not re-sync/reopen the suspect
inode and treat a later successful fsync as proof: Linux can have cleared dirty-page state after EIO. See the
primary study [Can Applications Recover from fsync
Failures?](https://research.cs.wisc.edu/adsl/Publications/atc20-cuttlefs.pdf).
Old files remain untouched for old readers until gc can reclaim them. Recovery sync failure exits that new
incarnation too; it does not loop until success. Unverifiable required bytes, acknowledged-prefix damage or
ambiguous corruption require a verified independent copy/operator repair and refuse admission; fresh copying
cannot recover lost data. A surviving complete valid request 7 is committed after this durable republication;
a genuinely partial final 7 is absent. A crash during recovery repeats validation and fresh-file construction,
never trusts an earlier pointer or a second sync on suspect data as proof of completion.

Checkpoint construction likewise prepares external work under a shared GC lease outside the writer lock,
then revalidates its covered head and publishes using prepared resources under the writer lock.
A checkpoint is a content-addressed, verified descriptor of the full domain map, logical revisions, retained
transaction outcomes and coverage through C. Persist it and every referenced object before atomically publishing
and syncing its pointer. It is a rebuildable publication index over the existing versions and #905 rows, not
another content-merge history. Crash before pointer publication uses the old checkpoint plus journal; crash
after uses the new one plus suffix. Trim the journal inventory only after the checkpoint pointer is durable; until
then it can retain covered
records, which replay checks against the checkpoint boundary and does not apply twice. Checkpoint projection
files can lag and are rebuilt, not read as authority.
Checkpointing/flush has extra I/O; amortization and flat session-cost proof remain #905/#911 acceptance work.

## D5 — Flush, gc, independent processes and read-only access

A flush captures a cut F, writes #781 delta products for exactly its per-collection covered commits, then
publishes one **representation transaction** under the same CAS protocol. Its inputs include the expected
sealed parent and coverage F. The new descriptor folds commits through F into sealed members and retains every
later commit in the suffix; it does not overwrite newer row state. A losing compactor gets a CAS error and its
unpublished objects are reclaimable. No implicit retry is hidden. The transaction can replace several collection
representations at once. Logical row revisions and application receipts do not change merely because of flush.

Memory views belong to Tessera's durable reader. Mutable writer buffers are frozen or copied at commit; retained
Arrow backing allocations are counted once in the owning pool, with per-reader references accounted as ADR-0071
requires. Embedder-owned views may supply matching immutable committed ranges, never invent a commit ID. A
snapshot handle retains its mapping through flush; dropping the memory cache can redirect reads only to the
**same cut's verified durable bytes**, not a newer source. Fragment handles follow #910's existing ownership and
reader-principal accounting: expiry stops new allocations/handles, but bytes stay charged until actually released.

**GC fairness and trimming.** Layout 4's `gc.intent` is an atomic control record (`idle` or a draining request
ID/incarnation), readable without writes. Only the fenced coordinator publishes/cancels it, serialized through its
control actor; this admission-control metadata does not mutate objects or lineage CAS. A gc request first publishes a
drain intent. Every cooperative shared-lease acquisition reads intent before taking `gc.lock` and checks it again
immediately afterwards; if draining, release it and return `SnapshotBusy` (query) or `CommitPreparationBusy` (write
preparation), before reading sources or appending. The RPC gate also rejects new admissions/preparations while
draining. New pin/ref-only mutations also return `MaintenanceBusy`; they cannot keep overtaking reclamation through
the writer lock. Caller-issued drain completion calls take scheduling priority after finite preexisting work, rather
than relying on flock fairness. Preexisting holders may finish and release leases. A continuous stream of new short
statements or writes therefore cannot keep joining the drain indefinitely.

GC still takes the writer lock first and **tries** exclusive `gc.lock`; on conflict it releases the writer lock and
returns `GcBusy { drain_request }`, preserving the drain intent. There is no wait for a reader under the writer lock
and no timer/retry loop. Lease-release notifications only update ready status; they never acquire locks or start an
attempt. Only the initial caller gc call or a later explicit completion call performs the guarded attempt. Neither
restart nor prioritization triggers a callerless sweep or retry. Explicit cancellation restores idle without deleting
data. The coordinator reports pending holders and retained bytes. A stopped or indefinitely long existing query or
preparation can still prevent completion indefinitely; OS locks are never stolen by age. A crashed coordinator's
intent is resumed by its fenced successor; its one recovery lease is an internal drain exemption, released before gc
completion. It admits no public work until completing or explicitly cancelling that request. Frozen readers instead
block coordinator startup with `CoordinatorBusy`; they cannot be bypassed by a drain request.

Under writer lock plus exclusive GC lease, mark user pins, the authoritative map, required checkpoint/journal
ranges and ordinary version/member reachability. Trim only closed journal segments whose records are covered
by the durable checkpoint and whose row payloads/receipts are no longer referenced by any retained source or
root. The checkpoint retains client request high-water marks/outcomes so trimming cannot permit duplicate apply.
Persist/sync an inventory excluding those segments **before** unlinking them; a crash before publication keeps
the old files, and one after leaves unreferenced files for the next sweep. Never unlink the active segment or
a segment mixing removable records with still-needed rows. Flush/compaction and checkpointing make rows sealed
and segments eligible; gc reports `TrimRequiresFlush` and retained bytes if unflushed rows prevent trimming.
Any requested flush/checkpoint preparation runs outside the writer lock using a finite internal maintenance
lease, then drops that lease before the guarded gc attempt. It is explicit maintenance, not hidden compaction.
No flush, checkpoint or rotation has an unguarded deletion path. Completing/cancelling the request publishes idle.

Thus steady new traffic cannot starve an accepted drain, but there is no bounded-time guarantee against an
existing stalled holder, slow storage or a missing completion call. The drain deliberately rejects new queries
and preparations while maintenance waits, even if gc has not yet acquired its exclusive lease; report this
availability cost. P11 under the filed issue #944 owns intent, fairness, trimming and their conformance tests.

The coordinator's admission handler does not wait for the writer lock: it reads a fully published catalog
pointer. The reader acquires its GC lease before loading that pointer. If gc already has the exclusive lease,
admission returns `SnapshotBusy`; if a reader has it, gc cannot reclaim its selected sources. The lock order
has no cycle: coordinator fence is outermost for mutations, writer lock precedes a **nonblocking** GC attempt,
and reader lease holders never request a blocking writer lock as part of admission.

For independent local processes, tokens/descriptors and immutable Arrow batches are served by the same Tessera
source interface over a local transport; no new raw shared-memory ABI is required. A client can map the repository
read-only and hold a shared lock on its read-only `gc.lock` descriptor; SELECT performs no repository writes.
Admission to a live changing repository still needs the coordinator to certify the synced prefix. Merely reading
the journal tail could see an unsynced complete record, so it is not a read-only shortcut.

A fully offline read-only repository uses **frozen mode**: try a nonblocking shared `coordinator.lock`, excluding any
writer incarnation, then acquire the shared GC lease and require a clean-shutdown/frozen-export descriptor durably
written by the coordinator
that binds the checkpoint, exact journal lengths and head commitment. A writer invalidates that descriptor
durably before its first mutation of a session. A busy frozen-mode fence returns `CoordinatorBusy`, never waits
for a live writer to exit. Frozen readers hold the shared fence and GC lease for their
lifetime; writer startup refuses with `CoordinatorBusy` until they release it, rather than waiting for fairness. If
the export is dirty, incomplete or crash recovery is
needed, return `RecoveryRequired`; a writable recovery must precede read-only access. Never silently serve an
older cut as current. This costs a service for live read-only access, or exclusive frozen ownership for offline
access. Network filesystems and object stores require #288's accepted fencing protocol before supporting this
coordinator; no local `flock` guarantee is claimed there.

## Costs, limits and rejected alternatives

This introduces a single publication bottleneck and coordinator availability dependency. Slow disk sync blocks
writes; slow replay blocks new admissions. Admission itself takes a shared GC lock and a catalog read, with no
per-SELECT fsync. Preparation, immutable map updates, batch transport, BLAKE3 verification and retention all cost
CPU/memory/I/O. Group commit may amortize sync under #798, but must publish a prefix of whole transactions.
No latency, throughput, replay-time or memory numbers have been measured for this protocol. #905/#911's budget
remains a required measurement on reference storage; this ADR does not claim to satisfy it by construction.

| Alternative | Decision and reason |
|---|---|
| One fenced domain journal/catalog | Chosen; one durable commit point and one read linearization point |
| Vector of per-writer watermarks | Rejected by owner, 2026-12-01; no global atomic cut |
| Shared GC lease alone | Rejected; protects lifetime but does not serialize visibility |
| Publish independent ref files in a loop | Rejected; readers/crashes can observe partial multi-collection updates |
| Durable cut-root ref per small commit | Rejected; adds per-commit object/ref syncs to #905's row path |
| Read journal end without coordinator | Rejected; complete bytes can precede sync and publication |
| Independent writer timestamps | Rejected; clocks and asynchronous durable prefixes do not define a commit point |
| cross-repository cut now (distributed consensus in this ADR) | Rejected by owner, 2026-12-06; deferred to #288 |
| Fail over on elapsed-time lease expiry | Rejected; can leave two live publishers; OS fence is the authority |
| Keep layout-2/3 live-ref semantics as a fallback | Rejected; creates two authorities and weakens the owner's cut |

## Conformance and failure proof

Future implementation tests under #944 must fail before their changes and pass afterwards; no such runtime
behavior is claimed implemented by these ADRs. Use deterministic gates and a simple serial replay oracle.

| Test | Required result |
|---|---|
| Independent writers | Gate two processes at publication; every multi-collection read equals one complete prefix |
| One multi-collection transaction | Nodes/edges and receipt appear in both collections or neither, never mixed |
| Read-after-ack | Admission after acknowledged C includes C; concurrent admission selects whole old/new state |
| Preconditions | Two writers expect the same row revision; one succeeds, one gets a typed refusal |
| Ref CAS and flush | Matching sealed hash with changed logical coverage cannot overwrite the newer suffix |
| Unsynced record | Reader cannot observe appended but unsynced bytes before catalog publication |
| Crash seams | Crash at each write/sync/publication seam; acknowledged records replay exactly once |
| Sync EIO / request 7 | Outcome-unknown, process exit, fresh-inode copy; lookup 7 prevents reissue as 8 |
| False second fsync | EIO then apparent success on old inode is never accepted as recovery durability |
| Drain and trim | New leases refuse, old ones drain; checkpoint/inventory-before-unlink preserves outcomes |
| Rendezvous | Stale/wrong incarnation refuses; only the fence winner replaces endpoints; frozen startup refuses |
| Corruption | Bad complete frame, domain, sequence, schema or checkpoint refuses; only partial tail is excluded |
| Checkpoint interruption | Crash at each pointer seam; replay equals oracle, no missing or duplicated row commits |
| Lease lifetime | Old cuts survive forget/flush/rotation; gc busy until released; new preparations refuse |
| Restart/fencing | Second coordinator refused; stale incarnation cannot publish; old retained cut never changes |
| Read-only | Live read-only client writes nothing; clean frozen mode works; dirty offline mode refuses |
| `DifferentCommitDomains` | Typed precondition refusal for cross-domain queries/commits; no rows or mutation |
| Bounded implementation | Catalog/replay spill accounted; no manager acquisition or new spill inside writer lock |

The sync-error fixture appends client request 7 completely, injects EIO at sync, and observes
`CommitOutcomeUnknown(7)` plus coordinator process exit. The fake storage layer would return success for a second sync
on that old inode; assert that call never happens. Fresh recovery verifies and copies the candidate bytes into new
inodes, syncs/publishes them, then lookup 7 returns committed: the SDK must not resend the operation as request 8. In
the partial-tail variant, lookup after successful recovery durably records Abort(7), then returns
`NotCommitted(Aborted)`; an explicit new request 8 applies the intent once and 7 can never commit. While lookup is
unavailable/unknown/expired the pending client operation cannot advance to 8. Inject copy/new-file-sync/inventory
failures too: no cut is admitted and no same-incarnation retry is made. Repeated recovery failure requires
storage/operator action, not a supervisor loop until fsync appears successful.

The live-coordinator fixture gates request 7 during preparation outside the writer lock, disconnects its client,
and looks it up. Assert Abort(7) is synced/published before the negative answer. Release the old worker and assert
it cannot append or change rows; its buffers/lease are released only when it stops. Explicit request 8 then
applies once. Repeat with crash/replay after the abort. In the opposite race, let 7 own publication first:
lookup waits and returns committed, never not-committed. Inject abort sync EIO: only unknown plus process exit,
never a negative answer; fresh recovery settles the surviving abort/commit or records a new abort as appropriate.
Resend request 7 with the same payload after Abort(7): return the retained aborted outcome (or `OutcomeExpired`
after detail expiry), never append Txn(7) or apply rows. Conflicting payloads still refuse. A hand-made journal
containing `Abort(7)` followed by `Txn(7)`, with otherwise valid framing, sequence and digests, must refuse replay
as an already-consumed request number; it cannot admit a cut or expose Txn(7)'s rows. Repeat with Abort(7) in a
checkpoint and Txn(7) in its suffix, and with duplicate Txn(7) frames.

## Ordered implementation sub-issues (list only; do not file)

All remain under #944, with primitive integration assigned to #905/#910/#947 as indicated. Each step is one
reviewed commit, at most 400 changed lines including tests and docs; split further if needed. Steps P1–P7
ship in one PR reviewed per commit: layout 4 cannot be enabled with incomplete publication or recovery.
Subsequent steps may be separate PRs; global-cut query admission ships only after P14.

| Step | Change | Depends on | Line cap |
|---|---|---|---|
| P1 | Domain identity, layout 4 and stable coordinator fence, strict open tests | ADR-0069 steps 1–3 | 300 |
| P2 | Compact framed record, header/AEAD context and sequence/length/hash corruption tests | P1; #905 encoding | 400 |
| P3 | Catalog/CAS, no file bypass; cross-domain commit refusal/tests | P2; ADR-0067 CAS | 400 |
| P4 | Durable publication/abort lookup, client state and fatal-exit tests | P3; #905 | 400 |
| P5 | Prepared catalog publication and memory reservation/replay fence | P4; ADR-0071 S1–S7 | 350 |
| P6 | Fresh-inode recovery, torn tails, segment rotation and EIO/crash seams | P4–P5 | 400 |
| P7 | Atomic checkpoint pointer and layout-4 ref projections | P6 | 400 |
| P8 | Token/read linearization/dependencies; cross-domain query refusal/tests | P5–P7 | 350 |
| P9 | Tessera-owned committed memory/source adapter, accounted lifetimes | P8; #910; ADR-0071 S1–S4 | 400 |
| P10 | Flush CAS/coverage transaction and later-suffix preservation | P9; #781 | 400 |
| P11 | Drain intent, guarded gc, checkpoint-based journal trim and tests | P7, P10 | 400 |
| P12 | Rendezvous/handshake, nonblocking startup fence and stale-token tests | P8–P11 | 400 |
| P13 | Clean frozen descriptor, writer invalidation and read-only tests | P7, P12 | 350 |
| P14 | Independent-writer/read-only/crash conformance and public contract | P12–P13; ADR-0071 S12 | 400 |
| P15 | Commit/replay/cut costs and session growth on reference storage | P14; #905/#911 | 350 |
| P16 | ADR-0067 and ADR-0036 pointers, layout/CAS/authority documentation | P14–P15 | 150 |

P1 requires ADR-0069 steps 1–3, including the GC lease; no fence/types step bypasses that dependency. A combined
layout-4 implementation can keep the layout-3 changes private until P1–P7 land; no intermediate repository needs
to be created or converted. P15's measurement commands and results belong in the performance book, not invented
in this design-only change.

## Owner decision (2026-12-06)

ADR-0070 covers **one fenced domain**: one coordinator, sequencer and journal per repository/fenced domain.
Cross-domain queries and commits return `DifferentCommitDomains`; this is a precondition refusal, not an
outcome-unknown result. Cross-repository atomicity is out of scope and deferred to the distributed path #288.
Collections requiring one atomic cut must reside in the same domain. This limits dataset placement and query
composition; independent writers within that domain remain covered by the complete protocol.

P3 implements and tests cross-domain commit refusal before request preparation or journal/ref mutation. P8
implements and tests query refusal before cut acquisition or execution, including nested dependencies and
copies with matching UUIDs but separate authorities. Assert zero journal/ref changes and zero returned rows.
Both fit their existing 400/350-line caps; the three-ADR plan remains 52 steps (19 + 16 + 17).

## Open questions for the owner

None; the cross-repository scope question is decided above.
