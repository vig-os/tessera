# ADR-0072 — Commit-log encoding for small keyed commits

Status: **Proposed** (2026-12-07; revision 1). Design only for [#905](https://github.com/vig-os/tessera/issues/905).
Completes the payload hand-off in [ADR-0070 D1/D4](0070-global-atomic-query-cuts.md); uses
[ADR-0069](0069-keyed-collection-provider.md) for reads and
[ADR-0071](0071-query-memory-and-verified-spill.md) for reservations and universally encrypted spill.
Owner choices O1–O3 below remain open; the corresponding publication features must not ship before those rulings.

## Context and boundaries

Issue #905 and its seven comments require one durable record containing several collections' row changes and
one caller receipt, key preconditions, replay and pinned `(sealed_current_manifest_hash, log_watermark)` reads.
The corrected [2026-11-21 owner direction](https://github.com/vig-os/tessera/issues/905#issuecomment-7053588910)
requires an internal log, one sync for `committed` writes and no session-cost growth; it does not select Arrow IPC.
ADR-0070 already accepts that journal sync is the commit point, including small changed rows in the record.
ADR-0026 is Proposed and scoped to streaming >RAM ingest: its staged-fragment rule does not require encoding
small keyed transactions as Vortex first. One canonical sealed Vortex encoder remains; later flush is a
representation change. No ADR-0026 approval gate or second logical commit point is introduced here.

ADR-0070 owns framing/publication/recovery/fencing; this ADR owns the compact metadata and operation payload
inside that frame. ADR-0070 D4/P6 owns segment header, inventory and checkpoint-pointer byte formats, including
logical-to-physical generation mapping; those are not row-codec fields. Its implementation must specify and
review those formats under P6 before shipping. This hand-off leaves no row-payload choice to P2.
Local coherent filesystem support and cross-domain refusal remain ADR-0070's; browser/mobile/object stores
need #288's separate backend protocol. #780/#781 remain OPEN and own logical keys and delta semantics.

## D1 — Compact binary metadata, catalog schemas and canonical cells

Choose codec 1: canonical, uncompressed, schema-directed binary metadata and rows. JSON with repeated field
names, full schemas and hex hashes per record cannot fit the one-row byte budget. Schema descriptors instead
live once in the verified catalog. Tokens/checkpoints keep ADR-0070's canonical I-JSON/JCS metadata contract;
this internal codec does not change sealed formats, identities or application database APIs.

Every integer below is unsigned little-endian unless explicitly signed; UUIDs are 16 RFC byte-order bytes,
hashes are raw 32-byte BLAKE3 digests. `bytes` means `u32 length || exact bytes`, `text` is `bytes` containing
valid UTF-8 without normalization. Booleans/tags are one byte with only listed values legal. Counts are u32;
arrays have exactly their declared count, no padding, offsets, implicit fields or trailing bytes. `\0` in a
hash domain denotes one NUL byte. Overflow, noncanonical encodings and unknown versions/tags refuse.

A catalog entry is `{lineage_uuid, table_id, path, schema_hash, S, key_ordinals}`: `table_id` is a nonzero u32
equal to one plus its position in the catalog's table array sorted by unsigned UTF-8 path bytes; duplicate paths
and u32 overflow refuse. A catalog is immutable within an epoch, so a table ID cannot be rebound without an
epoch change. `path` is the logical-table path, S the canonical logical schema (no physical row count), and
`key_ordinals` the ordered key columns.
`schema_hash = BLAKE3(JCS({path,S,key_ordinals}))`, using ADR-0020/0066 canonical metadata, wide integers as
strings. The catalog is content addressed; install/verify it durably with sealed-object publication, then
reference it from the authoritative checkpoint/state. A row frame repeats only table ID and schema hash.
Missing catalog bytes/hash mismatch refuse, never fetch an ambient schema by name. Schema changes require a
whole-version transition and fresh epoch; no implicit widening or type-dependent feature fallback.

### Exact metadata and payload grammar

The codec returns `(metadata, payload, request_id, frame_kind)`; it never appends, syncs or publishes.
Metadata is the following concatenation; payload is the groups' checks and operations in metadata order,
then mutation bodies in metadata order, then exactly `receipt_length` opaque caller bytes.

| Metadata field, in order | Encoding |
|---|---|
| Codec | u8 = 1 |
| Original request digest | 32 bytes |
| Group count G, mutation count U, receipt length R | u32 each |
| G group descriptors | Grammar below |
| U mutation descriptors | u8 opcode, text ref name (empty only for registration) |

A group descriptor is `lineage_uuid[16] || table_id:u32 || schema_hash[32] || replacement_epoch:u64 ||
cas_mode:u8 || [CAS state] || check_count:u32 || operation_count:u32`. Groups are unique and sorted by
unsigned UUID bytes, then numeric table ID. Every table of one lineage declares the same epoch/CAS mode/state.
CAS mode 0 is **no collection precondition**; it carries no CAS state. CAS mode 1 carries `State` below.
The mandatory epoch/schema binding is a whole-version guard, not a check on unrelated keys or flushes.
No schema, request ID or full collection state is duplicated in the common row-only metadata.

A check is `Key || check_tag:u8 || [revision]`: tag 0 means logically absent, tag 1 means equal to the scoped
key revision `(epoch:u64, last_change:u64)`. The group/key supply its scope. A check may name an unwritten key;
check-only groups do not advance its collection revision.
An operation is `Key || op:u8 || body`: 0 upsert, 1 delete, 2 redirect. Upsert body has the non-key cells in S
column order; insert key cells into their S positions when reconstructing the full row. Delete has no body;
redirect body is a destination Key in the same schema. Receipt bytes are copied exactly once, including the
empty case, without interpretation; the returned outcome separately supplies request ID and C.

Checks and operations are separately sorted by unsigned lexicographic **encoded Key bytes**, with unique keys
within each array. This byte order is fixed independently of #780's numeric/logical comparator; it defines
serialization only, not query ranking. Key eligibility/equality must be validated against #780 before enabling
row publication; #781 must accept the operation envelope before enabling redirects/flush. J1–J2's byte grammar
and scalar fixtures need neither open issue to be settled. J3/J4/J8 do need the accepted contracts.

Version 1 refuses repeated operations on one key with `DuplicateOperation` before append. This gives one
unambiguous final intent and avoids inventing #781's still-open within-delta conflict winner. Callers explicitly
collapse their own ordered edits before submission; the library neither silently reorders conflicts nor retries.
Distinct records still resolve in domain C order. #781 owns reference-resolution behavior for redirects.

### Cells and keys

A cell includes a presence byte: 0 NULL, 1 present. NULL has no value bytes and requires a nullable column.
Present signed integers use declared-width two's complement; unsigned integers use declared width. `f4`/`f8`
preserve input IEEE-754 bits, including NaN payloads and signed zero; no arithmetic/normalization is performed.
Bool is exactly one 0/1 value byte; `str` is `u64 byte_length || UTF-8 bytes`. These are the current supported
`ColumnData` scalar types; unsupported types refuse before append and need a versioned extension.
Bytes under NULL are omitted. Cross-arch stability is a property of identical typed input bits, not native layout.

Key is the concatenation of **all** key cells, including their presence bytes, in catalog key-column order.
Codec 1 permits only non-nullable integer/bool/string key columns: catalog installation, preparation and replay
all enforce that rule and refuse NULL key cells. A nullable composite key is refused, never encoded by omitting
a component. Thus `(NULL,x)` cannot alias `(x,NULL)`. Floats are allowed as values, not keys in this version.
Define `key_hash = BLAKE3("tessera-key-v1\0" || lineage_uuid || table_id:u32 || schema_hash || Key)`.
Byte equality must agree with #780 key equality; an incompatible accepted #780 contract blocks J3, not an
implicit second key interpretation. Full Key bytes are retained to disambiguate any hash-index collision.

## D2 — CAS, revision scope and exact state transitions

The following CAS/retention semantics are the **recommended O2/O3 profile**, not owner approval by implication.
Preparation fixes all caller bytes and selected preconditions before registering the request digest.
Publication checks those exact conditions against newest committed state; it never fills in a missing expected
revision, edits the request or silently retries. Two clients updating different keys with CAS mode 0 and
satisfied independent key checks may both commit, in either order. Same-key equal-revision contenders yield
one success and one typed `PreconditionFailed`. A caller choosing mode 1 intentionally conflicts on any
collection revision/representation change. No undeclared predicate receives phantom protection.

Let `State = sealed_hash[32] || logical_revision:u64 || folded_through:u64 || replacement_epoch:u64`.
Domain is supplied by the frame; API logical revision is `(domain, logical_revision)`. Empty genesis is 0 for
all three counters and has no target (Target tag 0). First content publication at C gives logical revision C,
epoch C and folded-through C. Only collections with row operations advance logical revision to C,
preserving epoch/sealed/folded;
flush preserves logical revision and epoch and advances folded-through to F. Abort changes none of them.
A whole-version replacement/import/set_ref sets logical revision, epoch and folded-through to C, even when
repointing to the same hash: an explicit replacement invalidates prior key assumptions. Counter overflow refuses.
This explicitly extends ADR-0070's row-revision description to whole-content replacement; PR text proposes
that clarification. A forgotten/recreated lineage starts a fresh epoch at its new C; epochs never repeat.

`Target = tag:u8`: 0 absent (no bytes), 1 product (`manifest_hash[32]`), 2 collection (`State`). These tags are
internal binary encodings of ADR-0067's existing typed targets, not a replacement for its projection-file grammar.
A mutation's body is selected by its metadata opcode; ref names are decoded ADR-0067 lineage names, sorted by
unsigned UTF-8 bytes and unique. Validate its name bounds, kind, lineage identity, supersedes and member closure.

| Opcode | Mutation body, in byte order | Mandatory precondition / resulting state |
|---|---|---|
| 0 Replace | Target expected; u8 new kind; hash new seal; hash catalog | Exact Target CAS; replace content |
| 1 Forget | Target expected | Exact present Target CAS; remove lineage |
| 2 Register | UUID client; text principal | Internal authority; client must never have existed |
| 3 Represent | hash old seal; u64 old fold; u64 epoch; u64 F; hash cut; hash new seal | Representation CAS below |

Replace new kind is 1 product or 2 collection; a product carries an all-zero catalog hash. A collection's
catalog hash names exactly its tables/schemas/keys. A collection replacement starts an empty revision index
against the new sealed baseline, with epoch/coverage C and no old suffix; exact old logical revision CAS
prevents discarding unnoticed unsealed writes. Target absent is legal only for initial creation. Forget requires
a present expected target. No row group may share a lineage with a mutation in the same record. Registration
has an empty ref name and is sorted first; at most one registration per record. Other mutations use nonempty refs;
resolved lineage IDs must also be unique.

Represent applies only to a collection: require matching latest sealed hash, old fold and epoch, plus the
immutable cut commitment at F proving exact folded coverage and the matching catalog. Require old fold <= F
and F no later than the preparation cut. New seal's validated #781 delta closure covers exactly that interval.
Preserve the latest logical revision, revision index and every suffix operation after F; no latest logical-C
match is demanded, so unrelated later rows can coexist. A different sealed parent/coverage/epoch refuses
`RefMoved`. This is explicit representation CAS, not rewriting a stale caller expectation. New objects are
durable before the frame; losing preparations remain reclaimable. Parent membership changes (#947) are Replace
mutations with their own exact Target CAS in the same record. Row-only commits need no collection CAS unless
the caller explicitly chooses mode 1. Replace, Forget and Represent must always carry the CAS specified here.

### Key revisions, storage and whole-version swaps

A public key revision binds `(domain, lineage_uuid, table_id, schema_hash, key_hash, epoch, last_change)`.
`epoch` is the current replacement_epoch. In a new sealed baseline every key (present or absent) starts at
last_change 0; a journal operation sets last_change C, including delete and redirect. The token is checked only
for its exact group/key scope. A whole-version swap changes epoch for **all** keys without scanning them;
a stale If-Match refuses even if the new version contains that key or uses the same seal. Unconditional row
writes still declare the epoch/schema against which they were prepared, so a swap during preparation refuses.
An absence check means current logical absence, deliberately allowing absent-delete-absent; revision checks
instead detect ABA, including delete/reinsert. Flush never resets last_change or epoch.

Under recommended O3, a content-addressed revision index stores `(full Key, last_change, operation state)`
for every key changed in the epoch, including tombstones. It is part of domain checkpoint state, outside
sealed row schemas: each collection checkpoint entry adds `{epoch, revision_root, revision_through}` (JCS hashes
and string u64s), alongside ADR-0070's map/outcomes. At checkpoint K the immutable index covers changes through K;
replay derives later index updates from the valid journal suffix. Catalog descriptors retain both root and suffix.
A flush checkpoints/retains this index independently of its folded row coverage. Journal trim is forbidden until
a durable checkpoint contains the equivalent revisions/outcomes and all retained sources are protected.
A tombstone cannot vanish merely because its row log was trimmed or its delta compacted.

Use a fixed-depth 256-bit hash radix index keyed by key_hash with collision leaves retaining/sorting full Keys;
path-copy only changed nodes. Prepare paths/buffers and verified collision runs outside the writer lock; source
cache eviction uses ADR-0071's accounted encrypted external runs. Publication fills those reserved path slots
from the newest catalog and checks only declared key/CAS conditions plus epoch/schema guards. Unrelated path
changes are not a hidden collection-CAS failure or a mutation of the digested request. This is the prepared
update algorithm, not resubmitting/retrying a transaction; it acquires no new grant, scratch run or spill lock.
Suffix records are the sole synchronous durable
index update: there is no revision-index object sync per row. Checkpoints build durable index objects off the
publication path, then publish roots under P7. Repeated changes to one key replace one live revision entry;
space is O(distinct changed keys plus tombstones), not O(commits). Old immutable roots/nodes stay until their
readers/checkpoints release them, then P11 reclaims them. An epoch swap retires the old root under the same leases.

This is bounded resident workspace and bounded-depth update work, **not** constant total storage or a measured
flat-cost proof. Adversarial hash collisions use bounded external leaf walks; they do not claim O(1) work.
Persist finite revision-byte/file quotas in domain configuration; use the existing ADR-0071 disk quotas for
temporary work. Reserve worst-case update/maintenance workspace before append; no capacity means typed
`RevisionCapacityExceeded` before commit, never forgotten tombstones or hidden retries. O3 must decide durable
retention/quota policy before J4/P7/P11 can ship; P15 measures checkpoint/write amplification and 100,000-commit
cost, including unique keys and repeated updates. Raising quotas is explicit reviewed configuration.

### Requests, internal records and registration bootstrap

Domain initialization durably seeds the reserved all-zero UUID internal client with high-water 0 in genesis
configuration/checkpoint. It is not dynamically registered; external callers cannot select it. Other clients
are fresh nonzero UUIDs bound to permission-checked principals by Register, a transaction of this internal
client. Its next request number is internal high-water + 1, assigned under the sequencer before digesting the
immutable registration request, not derived from an unknown future C. Recovery retains internal high-water and
registered identities forever as ADR-0070 requires; neither coordinator restart nor outcome expiry resets it.
Only after registration sync/publication may an external client's request 1 enter preparation.

Flush/representation and other coordinator maintenance likewise use that internal client's next number;
external mutations use their registered client's next number. Internal requests are sequenced one at a time,
with stable digest/outcome lookup on uncertainty; no new number replaces an unresolved operation. This supplies
transaction IDs for maintenance without a recursive registration record. Before dispatching an internal request,
persist its immutable codec bytes and an atomic/synced `internal.pending` intent descriptor containing exactly
`{number, payload_digest, intent_hash}` (JCS string u64 and hashes). P6 owns the physical intent/pointer format.
There is at most one pending internal intent. Startup resolves its original ID/digest through D3a, including a
durable Abort if absent, before another internal operation; missing/corrupt required intent refuses startup.
Clear its pointer durably only after a terminal outcome/high-water is durable. A crash at either pointer seam
must never reuse the number for different content. This extra metadata/object/directory sync is charged to
registration/maintenance, then amortized in full session reports; ordinary rows need no such intent or second
durable row outbox. Under recommended O1-A, encrypt intent bodies/descriptors too; the outer pointer commits
ciphertext only. Registration errors retain ADR-0070's unknown/exit/recovery behavior. P15 includes this maintenance
cost.

The request digest is `BLAKE3("tessera-request-v1\0" || domain_uuid || client_uuid || request_number:u64 ||
metadata_with_its_digest_zeroed || payload)`. It excludes assigned C, encryption nonces and frame context.
Abort metadata is codec 1, original request digest, G=U=R=0; payload empty. Its frame kind is Abort and its
request ID is the consumed request, **not** the internal aborting coordinator's ID. Do not recompute a digest
of the abort. ADR-0070 D3a retains the original outcome/high-water and refuses subsequent Txn for that ID.
Replay after a checkpoint reconstructs state once; duplicate consumed IDs after its boundary are corruption.
Application derivation keys and `built_from` remain declared row data, not an invented artifact identity.

## D3 — Framing hand-off, bounds and byte budget

ADR-0070 **P2 owns framing**. The following specifies its interface once, not a second row-owned frame writer.
P2 receives immutable codec bytes/request ID/kind, verifies the digest/CAS, assigns contiguous C and forms:

| Header field, in order | Encoding |
|---|---|
| Magic | 8 ASCII bytes `TSRAJNL1` |
| Frame version, kind, reserved | u16 = 1; u8 = 0 Txn / 1 Abort; u8 = 0 |
| Domain UUID, logical segment UUID | 16 bytes each |
| C, previous-record digest | u64; 32 bytes |
| Client UUID, request number | 16 bytes; u64 |
| Metadata length M, stored payload length P | u64 each |

Header is 124 bytes; frame is `header || metadata[M] || stored_payload[P] || digest[32]`, total `156+M+P`.
Digest is BLAKE3 over `"tessera-domain-frame-v1\0" || header || metadata || stored_payload`. It is the next
frame's predecessor, including across segments. Genesis starts C=1/predecessor zero; checkpoint/inventory
bind later predecessors. Abort and representation records advance C too. No per-collection sync/frame or mutable
head write is added. P2 verifies version/domain/kind/length/hash/sequence before codec decode and installs no
partial transaction. Tokens anchor expected born digests/proofs independently of mutable journal bytes.

O1 decides protection of the codec bytes. For the recommended encrypted profile, metadata remains the public
frame-routing fields above only: set M=0. Stored payload is `nonce[24] || ciphertext || tag[16]`, encrypting
`codec_metadata || codec_payload` with XChaCha20-Poly1305. AEAD associated data is the exact
124-byte header; the codec's counts determine the split
within authenticated plaintext. A segment's durable descriptor names the protected-key ID/suite; frame version
and segment descriptor distinguish this profile from the plaintext alternative (never auto-detect). A fresh
random nonce per attempt must not reuse a key/nonce; RNG failure refuses before append. BLAKE3 commits stored
ciphertext; AEAD verification precedes decoding. Durable keys cannot be ADR-0071's ephemeral job keys. O1 must
approve key recovery/rotation and descriptor format under P6 before encrypted publication ships. No plaintext
journal default is selected while O1 is open; all temporary spill is already universally encrypted by ADR-0071.

**Overhead derivation, not measurement.** One collection/table, no collection CAS/checks/mutations, empty receipt:
metadata is `1+32+3*4=45` bytes; group is `16+4+32+8+1+4+4=69`; frame overhead is 156. For the #911 six-column
probe, raw row is 358 bytes (8+1+1+8+40+300). Six presence bytes, two string lengths and one op tag add 23;
the key occurs once. Thus one-row total is `156+45+69+358+23=651` plaintext, or **691** with the proposed
24-byte nonce/16-byte tag. Ratios are 651/358 and 691/358, both <=2. A 100-row frame is
`156+45+69+100*(358+23)=38,370` bytes, or 38,410 encrypted, against 35,800 raw bytes. A receipt adds R bytes;
a revision check additionally repeats its encoded Key plus 17 bytes. CAS mode 1 adds 56 bytes per group.
These are arithmetic examples, not a claim that arbitrary tiny rows, receipts or many-collection commits fit.
The fixed-schema catalog/bootstrap/segment/index/checkpoint costs are amortized and included in staged/raw
reports, never excluded to manufacture a pass. Very small rows can fail the ratio; #911/P15 reports the complete
workload verdict without an exemption, and an unmet owner budget blocks release of that profile.

Check finite domain-configured limits before allocations: default total stored frame 16 MiB, decoded codec
metadata 1 MiB, groups 4,096, operations plus checks 65,536, catalog schema 256 KiB, cell 8 MiB, decode workspace
64 MiB. These are unmeasured engineering limits, not latency promises; encrypted overhead counts too. Check
all sums/products, UTF-8, presence/type/tag validity, exact counts/lengths, canonical ordering and catalog binding.
Unknown codec/schema/op refuses, without migration/coercion. An oversized submission gets typed `CommitTooLarge`
with the violated bound **before append**, no C/receipt/partial commit. The caller may explicitly prepare sealed
delta/base objects for #781 through the canonical encoder and publish their complete closure via Replace with exact
Target CAS; extra object/directory syncs then apply. Do not silently split an atomic request or relabel it cheap.
Large control mutations use that sealed-object path too; no larger hidden journal variant is introduced.

## D4 — Replay, torn tails, pinned reads and flush

Follow ADR-0070 D4/P6: exclusive fence/recovery gate and shared GC lease; checkpoint plus inventory-ordered
journal, bounded verification/replay outside writer lock, then revalidation and publication with prepared
resources. Reconstruct epochs, revision roots/suffix updates, request high-waters/outcomes and all collection
changes atomically. Checkpoint-covered frames are boundary-checked, not applied twice. Complete valid surviving
unacknowledged records are committed only after recovery's required durable republication.

Only a genuinely incomplete final active-tail frame can be excluded: a short matching header prefix, or a valid
header whose declared complete byte range extends beyond EOF, outside all trusted committed coverage. A complete
bad **last** frame refuses just like an interior bad frame. Size extension before data can leave a full-sized
zero-filled or garbage tail after an unacknowledged write; it is ambiguous corruption, **not** permission to
call it torn and discard it. Zero headers, wrong magic, bad hashes, impossible lengths and missing bytes inside
checkpoint/closed-segment commitments refuse recovery/admission. A fresh independent copy/operator repair may
be required even though that loses availability for an unacknowledged request; this is ADR-0070's strict rule,
not a guarantee of automatic recovery after every filesystem failure. No journal scanning past bad bytes.

On unclean start re-copy the verified candidate prefix into fresh inodes, sync files/directories and publish/sync
a new inventory before admissions/unknown resolution; rotate as P6 requires. Never truncate retained old inodes,
retry sync in the same incarnation or take an apparent second fsync success as proof after EIO. Append/sync
failure is outcome-unknown plus coordinator process exit; failed recovery exits too.

Admission authorizes and pins one ADR-0070 token: sealed current (base plus every sealed delta), folded coverage,
whole-domain watermark C and immutable suffix handles, with Tessera-owned committed memory. The consumer's
`(sealed_current_manifest_hash, log_watermark)` is a projection of that token, never two independent samples.
Retained sessions/cuts keep their mapping through flush/restart; unavailable necessary handles refuse, while
new statements acquire fresh cuts. Cache eviction reads the same cut's verified bytes, not newer current state.

Flush captures F and encodes precisely its covered #781 operations through the single canonical Vortex encoder.
Preserve #781 ordering/redirects and canonical row groups/leaves independently of journal transaction boundaries.
Publish all new sealed targets/parent transitions in one Represent/Replace transaction under D2 CAS; preserve
later suffixes, key revisions and application receipts. Before publication the old sealed state plus log is
authoritative; after, the new representation plus suffix is authoritative. Only P7/P11 checkpoint and guarded
inventory-before-unlink GC may reclaim closed segments, respecting #906 roots/leases and revision-index coverage.

## Owner decision required

### O1 — Journal encryption at rest

Options: (A) universally encrypt durable journal rows/receipts/catalog-sensitive metadata with recoverable
per-domain keys using XChaCha20-Poly1305; (B) require verified storage-layer encryption and leave journal bytes
plaintext at that layer; (C) explicitly accept plaintext. **Recommend A**, independent of sensitivity tags, matching
spill's universal
protection principle. Cost: durable protected key storage/recovery, rotation/backup policy, AEAD framing and
40 bytes per frame plus encrypted checkpoint/index/catalog/maintenance-intent handling. Unlike job spill, losing
these keys loses
committed data. Owner must approve key custody/recovery/rotation before J-E/P6/publication can ship; P2 can
implement opaque framing and payload fixtures meanwhile. B costs deployment enforcement and trusts storage
backups; C exposes durable rows/receipts and their backups. Neither is silently selected by this ADR.

### O2 — Collection-CAS semantics for row commits

Options: (A) D2's explicit mode 0 with scoped key checks and mandatory epoch/schema guard, optional mode 1;
(B) require whole-collection CAS for every row commit. **Recommend A**: independent-key writers coexist,
while whole-version/representation changes still use mandatory CAS. Cost: durable per-key revision machinery,
more precondition cases and conflict errors on swaps. B is simpler but unrelated keys conflict and callers
must explicitly resubmit new requests; silent retries or coordinator-filled expectations are invalid.
The selected policy blocks J3/J4/P3–P4 public row publication until owner approval; neither mode is advertised
as the accepted default before that decision. The bytes can represent both without a digest change at publication.

### O3 — Per-key revision retention

Options: (A) retain D2's revision/tombstone index for the full epoch, with explicit storage quotas and no expiry
of current-epoch tokens; (B) add explicit revision expiry/floors and return `RevisionExpired` for old tokens,
including absent/deleted keys. **Recommend A** for durable If-Match/ABA safety and no age-dependent lost updates.
Cost: storage proportional to all distinct changed/deleted keys, maintenance I/O, quota refusals and indefinitely
retained old-cut roots; no fixed total-disk promise. B bounds history only with a separately specified expiry
protocol, client-visible re-read/conflict handling and conservative invalidation; never silently turn an expired
tombstone into baseline revision 0. Owner must decide retention/quota policy before J4/J-R/P7/P11 can ship.
ADR-0070 checkpoint fields need the proposed revision-root/epoch extension described in D2 and the PR body.

These are #905 design questions, not decisions on kit D61, kit#97 durability tags or acquisition ADRs.
No amendment to ADR-0069/0070/0071 is made by this document; proposed clarifications/extensions are in the PR body.

## Alternatives, consequences and budget

| Alternative | Decision and reason |
|---|---|
| Compact binary, catalog schema references | Chosen; exact scalar bytes and explicit bounds; new codec/goldens |
| Arrow IPC per commit | Reject: canonical buffer/dictionary profile and per-record/schema overhead |
| JSON metadata/rows | Reject: field/hash/schema repetition and float/wide-number representation costs |
| Vortex fragment per commit | Streaming ingest keeps it; avoid small-commit encode/object-sync cost |
| Separate row store or receipt log | Reject: second authority breaks atomic rows/receipt coverage |

The owner budget for `committed` commits up to 100 rows remains p50 <=2 ms, p99 <=10 ms, >=500 commits/s,
flat cost through 100,000 commits and <=2 times raw row bytes staged, including journal, on reference local storage.
One row commit has one journal sync across collections/receipt; group commit stays #798 and acknowledges only
synced whole transactions. No latency result for this codec is claimed. #911/P15 measures preparation, encode,
sequencer wait, append/sync/publication, end-to-end ack, replay memory/time, index/flush/checkpoint costs, staged
bytes and syscalls. Use 1/100/10,000-row shapes, single/concurrent writers, receipts/checks and group commit;
record quiet reference hardware/filesystem/load/configuration. Keep the probe's three-trial median p50/rate,
worst p99 and first/last-tenth <=1.2 interpretation explicit. Measure growth at both 1 and 100 rows, with unique
keys and repeated updates, and include maintenance/amortized catalog/key overhead. Publish commands/raw verdicts
in the performance book. Codecs, catalogs and revision indexes reserve/account memory under ADR-0071; spill is
encrypted/verified, and no spill-manager acquisition, scratch write or new memory grant occurs under writer lock.

## Conformance and ordered implementation plan (list only; do not file)

Each implementation gate first fails before its code and passes afterward; no runtime proof is claimed here.

| Gate | Required result |
|---|---|
| Codec | Cross-arch goldens, nullable composite rejection, special float bits, schema/catalog/version refusal |
| Concurrency | Different-key mode-0 commits both succeed; same-key checks one succeeds; mode-1 conflict explicit |
| Replacement | Import/set_ref/same-hash swap/forget-recreate invalidate old key revisions; stale preparation refuses |
| Revision lifetime | Delete/reinsert, flush, checkpoint/trim/restart retain ABA checks; quotas refuse before append |
| Tail | Every-byte truncation; complete bad final frame; full-sized zero-filled/garbage tails refuse |
| Publication | Atomic rows/receipt; duplicate/aborted IDs refuse; registration/restart bootstrap |
| Recovery/flush | EIO fatal exit/fresh-inode republication; later suffix/old cuts survive; sealed bytes match batch |
| Resources | Oversize typed refusal/sealed-object route; collision/quota/spill oracle; P15 full budget verdict |

Every row below is a reviewed commit <=400 changed lines, including tests/docs. P2's current 400-line row cannot
also contain all codec work: propose **P2a/P2b/P2c** for J1/J2/J3, each <=400, in the PR body. P2 framing itself
retains its own 400-line cap. All stay inside ADR-0070's P1–P7 one-PR landing unit; no incomplete layout-4 path ships.
Owner questions gate semantics/protection as specified above, not basic byte-codec fixture development.

| Step | Change | Dependencies | ADR-0070 hand-off | Cap |
|---|---|---|---|---|
| J1 | Metadata/catalog-reference grammar, digest/limits and rejection goldens | P1 domain identity | P2a -> P2 | 350 |
| J2 | Scalar/key bytes, byte ordering and bounded cross-arch fixtures | J1 | P2b -> P2 | 400 |
| J3 | Operations/checks/receipt codec and exact mutation validation | J2; #780/#781; O2 | P2c -> P2–P3 | 400 |
| J4 | Key epochs/CAS, registration/internal IDs and concurrent-write tests | J3; P3; O2/O3 | P4 | 400 |
| J-E | Approved durable-key/envelope integration and corruption fixtures | J3; O1 | P6 | 400 |
| J5 | Prepared catalog/reservation integration; no public source adapter yet | J4; ADR-0071 S1–S7 | P5 | 400 |
| J-R | Revision-index checkpoint/suffix/retention and quota fixtures | J5; O3; P6 machinery | P7, P11 | 400 |
| J6 | Replay/tail/EIO/registration/duplicate-ID integration | J5; J-E; P6 machinery | P6–P7 | 400 |
| J7 | Immutable source adapter, pinned sealed-plus-C mapping/lifetimes | J6; J-R; P8; #910 | P9 | 350 |
| J8 | Canonical #781 flush, representation CAS and later-suffix tests | J7; #781; P7 | P10–P11 | 400 |
| J9 | Independent-process/cut/recovery/receipt conformance | J8; P12–P13; ADR-0071 S12 | P14 | 400 |
| J10 | Sync/latency/bytes/index/replay/growth proof and public contract | J9; #911 | P15–P16 | 350 |

J-E implements the selected O1 profile, not an assumption that A was approved. P6 owns the segment/inventory
byte specification; P7 owns checkpoint bytes including approved revision roots. P2's framing tests can use
opaque payload vectors without inventing either format. J-R/J6 integrate private P6 machinery before P7;
J7 alone exposes P9 sources after P8, avoiding a P5-to-P9 dependency shortcut.
