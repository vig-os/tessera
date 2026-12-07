# ADR-0072 — Commit-log encoding for small keyed commits

Status: **Proposed** (2026-12-07; revision 2). Design only for [#905](https://github.com/vig-os/tessera/issues/905).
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
review those formats under P6 before shipping. D3 is a proposed ADR-0070 P2 amendment, not an accepted framing
change owned by this payload ADR. This hand-off leaves no row-payload choice to P2.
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
| 0 Replace | Target expected; UUID lineage; u8 kind; hash seal; hash catalog | Exact Target CAS; replace content |
| 1 Forget | Target expected | Exact present Target CAS; remove lineage |
| 2 Register | UUID client; text principal | Internal authority; client must never have existed |
| 3 Represent | hash old seal; u64 old fold; u64 epoch; u64 F; hash cut; hash new seal | Representation CAS below |

Replace carries the lineage_uuid explicitly. For first creation the caller prepares a fresh nonzero UUIDv4
from the OS CSPRNG before request digesting; the coordinator validates that it has never been assigned in
this domain and persists its binding to the ref and sealed object's existing logical `id` in the checkpoint
plus journal. A collision is a typed refusal, never silent regeneration. This new lineage_uuid is an internal
routing handle, not the sealed identity: ADR-0067's `id` remains derived from `id_inputs` (including `fork`
where required). Existing-target Replace must use its recorded UUID and validate the sealed logical `id`;
a forget/recreate uses a fresh UUID, and historical UUID bindings remain reserved. No hash is truncated to a UUID.
New kind is 1 product or 2 collection; a product carries an all-zero catalog hash. A collection's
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
`epoch` is the current replacement_epoch. Only a Replace/creation baseline initializes every key (present or
absent) to last_change 0. Represent preserves revisions even though it writes new sealed bytes. A journal
operation sets last_change C, including delete and redirect. The token is checked only for its exact group/key
scope. A whole-version swap changes epoch for **all** keys without scanning them;
a stale If-Match refuses even if the new version contains that key or uses the same seal. Unconditional row
writes still declare the epoch/schema against which they were prepared, so a swap during preparation refuses.
An absence check means current logical absence, deliberately allowing absent-delete-absent; revision checks
instead detect ABA, including delete/reinsert. Flush never resets last_change or epoch.

Under recommended O3, a content-addressed revision index stores `(full Key, last_change, operation state)`
for every key changed in the epoch, including tombstones. It is part of domain checkpoint state, outside
sealed row schemas: each collection checkpoint entry adds `{epoch, revision_root, revision_through}` (JCS hashes
and string u64s), alongside ADR-0070's map/outcomes. At checkpoint K the immutable index covers changes through K;
replay derives later index updates from the valid journal suffix. Checkpoint/source descriptors retain both
root and suffix; the immutable schema catalog does not contain mutable revision roots.
A flush checkpoints/retains this index independently of its folded row coverage. Journal trim is forbidden until
a durable checkpoint contains the equivalent revisions/outcomes and all retained sources are protected.
A tombstone cannot vanish merely because its row log was trimmed or its delta compacted.

Use a compressed binary Patricia index with **fan-out 2**, keyed by the 256-bit key_hash, at most 256
branch decisions per lookup. Branches skip common bits; unary branches are omitted. The split is the first
MSB-first bit where a subtree's distinct key_hashes differ; left is 0 and right 1. Split indices strictly
increase down a path, so the shape is canonical for the key set. A nonempty leaf holds all full keys sharing one
key_hash, sorted by numeric table ID then unsigned Key bytes, with no duplicate pair; both branch children
are nonempty.

A plaintext node record is `body_length:u32 || body || node_hash[32]`, with no padding. Node hash is
`BLAKE3("tessera-revision-node-v1\0" || domain_uuid || lineage_uuid || epoch:u64 || body_length:u32 || body)`.
Children/root are these raw hashes; the all-zero root denotes the empty index. The checkpoint's schema
catalog supplies each table's key schema when recomputing a leaf's key_hash. Hash/checkpoint verification
also checks the canonical split/child membership and leaf order, never trusts an unchecked node locator.

| Node body | Exact bytes |
|---|---|
| Leaf, tag 0 | u8 = 0; u32 entry count; entries below |
| Leaf entry | table_id:u32; Key byte_length:u32; Key; last_change:u64; operation:u8 (0/1/2) |
| Branch, tag 1 | u8 = 1; split_bit:u16 (0..255); left_hash[32]; right_hash[32] |

For a noncolliding u64 key, Key is 9 bytes: entry 26, leaf record `4+1+4+26+32=67` bytes; a branch record is
`4+1+2+32+32+32=103` bytes. N noncolliding changed keys need N leaves and N-1 branches, or `170*N-103`
plaintext bytes (N >= 1), including each node's stored hash. Under recommended O1-A, a separate 24-byte nonce
and 16-byte tag per encrypted node makes leaves 107, branches 143, total **`250*N-143`**. The node records
and byte counts are fixed here; protected storage locators/key custody remain O1's protocol and any additional
mapping/envelope storage must be charged too. Node plaintext is not a public plaintext-hash index under O1-A.
A revision descriptor's JCS bytes and retained older roots/changed nodes are additional, not included in N.
Collisions pack several entries in one leaf; stream them with bounded verified buffers/external runs. Enforce
u32 body/count bounds and configured byte/file quotas before publication; an unrepresentable node refuses
`RevisionCapacityExceeded`, never loses an entry or allocates its declared size unchecked.

Path-copy only changed nodes. Prepare paths/buffers and verified collision runs outside the writer lock;
source-cache eviction uses ADR-0071's accounted encrypted external runs. Publication fills those reserved slots
from the newest published state and checks only declared key/CAS conditions plus epoch/schema guards. Unrelated
path changes are not a hidden collection-CAS failure or a mutation of the digested request. This prepared update
algorithm acquires no new grant, scratch run or spill lock and does not resubmit/retry a transaction.
Suffix records are the sole synchronous durable index update: no revision-index object sync per row. Checkpoints
build durable index objects off the publication path and publish roots under P7. Repeated changes to one key
replace one live entry; space is O(distinct changed keys plus tombstones), not O(commits). Old roots/changed nodes
stay until their readers/checkpoints release them, then P11 reclaims them. An epoch swap retires its old root
under the same leases. D3 counts the live index together with the untrimmed journal, rather than amortizing
away a permanent distinct-key cost.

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

## D3 — Proposed ADR-0070 P2 amendment: framing, bounds and byte budget

ADR-0070 **P2 owns framing**. The following is a proposed ADR-0070 P2 amendment; approval/implementation belongs
to that protocol. This payload ADR neither changes accepted ADR-0070 bytes nor introduces a second frame writer.
P2 receives immutable codec bytes/request ID/kind, verifies the digest/CAS, assigns contiguous C and forms:

| Header field, in order | Encoding |
|---|---|
| Magic | 8 ASCII bytes `TSRAJNL1` |
| Frame version, kind, reserved | u16 = 1 plaintext / 2 encrypted; u8 = 0 Txn / 1 Abort; u8 = 0 |
| Domain UUID, logical segment UUID | 16 bytes each |
| C, previous-record digest | u64; 32 bytes |
| Client UUID, request number | 16 bytes; u64 |
| Metadata length M, stored payload length P | u64 each |

These fields occupy 124 bytes. Append `header_digest[32]` to form the complete 156-byte header, where
`header_digest = BLAKE3("tessera-domain-header-v1\0" || header_fields[124])`. Read that fixed-size header and
verify its digest **before** using M/P to locate a frame end or classify EOF; a complete header with a bad
header digest refuses recovery/admission, even for the final frame. This includes a bit flip in M/P of an
ACKed final frame which would otherwise move its apparent end beyond EOF. A header can be treated as torn
only when it is a short matching header prefix outside trusted committed coverage, never a corrupt complete one.

Frame is `header_fields || header_digest || metadata[M] || stored_payload[P] || digest[32]`, total `188+M+P`.
The trailing digest is BLAKE3 over `"tessera-domain-frame-v1\0" || complete_header || metadata || stored_payload`.
It is the next frame's predecessor, including across segments. Genesis starts C=1/predecessor zero;
checkpoint/inventory bind later predecessors. Abort and representation records advance C too. No per-collection
sync/frame or mutable head write is added. After header-integrity validation P2 checks declared lengths against
finite limits, file range and trusted coverage, then verifies the whole frame before codec decode/publication.
Tokens anchor expected born digests/proofs independently of mutable bytes. Header/record hashes detect damage;
they are not authentication against an authorized malicious writer.

O1 decides protection of the codec bytes. For the recommended encrypted profile, metadata remains the public
frame-routing fields above only: set M=0. Stored payload is `nonce[24] || ciphertext || tag[16]`, encrypting
`codec_metadata || codec_payload` with XChaCha20-Poly1305. AEAD associated data is the exact
156-byte complete header, including header_digest; the codec's counts determine the split
within authenticated plaintext. Encrypted frames use version 2, plaintext frames version 1, both with the
header digest; unknown versions refuse. The segment's durable descriptor fixes the permitted version and
protected-key ID/suite. A disagreement refuses; never auto-detect or fall back to plaintext. A fresh
random nonce per attempt must not reuse a key/nonce; RNG failure refuses before append. BLAKE3 commits stored
ciphertext; AEAD verification precedes decoding. Durable keys cannot be ADR-0071's ephemeral job keys. O1 must
approve key recovery/rotation and descriptor format under P6 before encrypted publication ships. No plaintext
journal default is selected while O1 is open; all temporary spill is already universally encrypted by ADR-0071.

**Overhead derivation, not measurement.** One collection/table, no collection CAS/checks/mutations, empty receipt:
common metadata is `1+32+3*4=45`, group `16+4+32+8+1+4+4=69`, fixed frame overhead **188**, including the new
header digest. The #911 six-column row has 358 raw bytes (8+1+1+8+40+300); six presence bytes, two string
lengths and one op tag add 23, so its encoded operation is 381 bytes with the key stored once. Frame totals:

| Rows per commit | Raw bytes | Plaintext frame | O1-A encrypted frame |
|---|---|---|---|
| 1 | 358 | 683 | 723 |
| 100 | 35,800 | 38,402 | 38,442 |

The 40-byte encryption overhead is a nonce plus tag. Even the encrypted one-row **frame alone exceeds 716**
(2*358); revision 1's 691-byte arithmetic is superseded. A receipt adds R; a revision check repeats its Key
plus 17; CAS mode 1 adds 56 per group. Replace's new UUID is irrelevant to the row-only case above.

Include the persistent index: take T untrimmed commits of n new, noncolliding u64 keys each, checkpointed
without folding away the row journal; N=T*n. Assume one latest live index, with old superseded nodes reclaimed.
Plaintext journal plus nodes is `T*(302+381*n) + 170*T*n-103`; recommended O1-A+A (encrypted journal and
full-epoch encrypted index under O3-A) is **`T*(342+381*n) + 250*T*n-143`**. Neither node hashes nor the per-node AEAD
cost are omitted. Add Q bytes for the revision descriptor and S for all other live metadata/setup/locator
costs. For example `JCS({epoch:"1",revision_root:"blake3:<64 hex>",revision_through:"100001"})` is Q=131;
checkpoint field envelopes, its encryption and unrelated checkpoint state belong in S. Old retained roots
increase storage further. These formulas describe logical stored bytes; filesystem allocation/metadata and
transient checkpoint build peaks must also be reported by P15.

At n=1, large T gives **853/358 plaintext or 973/358 encrypted**, about 2.38x / 2.72x, before Q/T and S/T:
**unique one-row commits fail the <=2 budget by design** with this node format, not merely by an unmeasured risk.
At T=100,000, epoch 1 and Q=131, encrypted journal+index+descriptor is 97,299,988 bytes versus 35,800,000 raw,
already over budget before S. At n=100 the itemized encrypted cost tends to 63,442/35,800, about 1.77x; for
T=1,000, N=100,000, revision_through 1,001 and Q=129, it is 63,441,986 bytes versus 35,800,000 raw, below
2 while S stays within 8,158,014 bytes. These cuts include creation at C=1 followed by T row commits. These are
derivations, **not measurements or a full-profile pass**. For repeated writes to one
key N stays 1; plaintext 683-byte frames can fit after index/setup amortization, while encrypted 723-byte
one-row frames still fail even before the index. Receipts/checks/old cuts/maintenance consume more headroom.
No costs are silently excluded. The one-row failure blocks release of that shape under the unchanged budget;
O1/O3 approval is not a budget waiver. #905/#911/P15 must establish a compliant representation or obtain an
explicit owner budget decision before claiming that profile; this ADR does neither silently.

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

A short matching **header prefix** outside trusted committed coverage may be excluded as torn; a complete
header with a bad header digest must refuse before any M/P-based EOF decision. Only after the complete header's
independent digest verifies may a genuinely incomplete final body beyond EOF be excluded, provided no trusted
checkpoint/closed-segment commitment requires those bytes. This distinguishes a torn body under checked lengths
from a length-field bit flip; a complete bad last frame refuses exactly like an interior bad frame.

Test bit-flipping each M/P bit of a fully synced, ACKed final frame without changing its header digest: even
when the apparent end exceeds EOF, recovery refuses and never drops the acknowledged transaction. Also test
bad header-digest bytes, every-byte header/body truncation, and complete zero-filled/garbage tails. Size
extension before data can leave a full-sized bad tail after an unacknowledged write; it remains ambiguous
corruption, not permission to discard it. Zero headers, wrong magic, bad hashes, impossible lengths and missing
required committed bytes refuse admission; verified independent copy/operator repair may be required. This
availability cost follows ADR-0070's ambiguous-corruption rule; no scanning past bad bytes is allowed.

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
retained old-cut roots; no fixed total-disk promise. D3's node-inclusive derivation puts unique 358-byte
one-row commits at about 2.72x raw with recommended O1-A plus O3-A, so this shape misses <=2 even without extra
setup/old-root costs.
The 100-row itemized case is below 2, with explicitly bounded remaining headroom, not a measured pass.
Keeping A is still the recommended retention contract; satisfying its one-row byte budget needs a compliant
representation under #905/#911/P15 or an explicit owner budget ruling, not hidden revision expiry. B bounds
history only with a separately specified expiry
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
**Consequence:** O1-A+A with this explicit index/frame format fails <=2 for unique one-row 358-byte commits;
even repeated-key encrypted one-row frames exceed 2. The 100-row itemized shape and amortized plaintext
repeated-key shape can meet the arithmetic bound within D3's stated assumptions/headroom. Additional costs
and old-cut retention can worsen them; no full-profile compliance is claimed and the failed shape cannot ship
as budget-compliant. O1–O3 recommendations remain unchanged; their approval does not relax the budget.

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
| Tail | ACKed final frame M/P flips and bad header digests refuse before EOF classification |
| Tail truncation | Only short header prefixes / checked-header partial bodies qualify; zero/garbage tails refuse |
| Publication | Atomic rows/receipt; duplicate/aborted IDs refuse; registration/restart bootstrap |
| Recovery/flush | EIO fatal exit/fresh-inode republication; later suffix/old cuts survive; sealed bytes match batch |
| Resources | Oversize typed refusal/sealed-object route; collision/quota/spill oracle; P15 full budget verdict |

Every row below is a reviewed commit <=400 changed lines, including tests/docs. Propose **P2a/P2b/P2c**
for J1/J2/J3 as separate prerequisites of P2's own capped framing work in the PR body. J1–J6, J-E and J-R
are private codec/publication/recovery/checkpoint work within ADR-0070's P1–P7 single-PR landing unit.
J6 completes its P6 integration **before** J-R's P7 integration. J7 onward is later P9–P16 work, not part of
that landing claim. Owner choices gate semantics/protection as above; no incomplete layout-4 path ships.

| Step | Change | Dependencies | ADR-0070 hand-off | Cap |
|---|---|---|---|---|
| J1 | Metadata/catalog references, digest/limits and rejection goldens | P1 domain identity | P2a -> P2 | 350 |
| J2 | Scalar/key bytes, byte ordering and bounded cross-arch fixtures | J1 | P2b -> P2 | 400 |
| J3 | Operation/check/receipt codec and exact mutations | J2; #780/#781; O2 | P2c -> P2–P3 | 400 |
| J4 | Key epochs/CAS, registration/internal IDs and concurrency | J3; P3; O2/O3 | P4 | 400 |
| J-E | Approved durable-key/envelope integration and corruption fixtures | J3; O1 | P6 prerequisite | 400 |
| J5 | Prepared catalog/reservation integration; no public source adapter | J4; ADR-0071 S1–S7 | P5 | 400 |
| J6 | Replay/header/tail/EIO/registration/duplicate-ID integration | J5; J-E; P6 machinery | P6 | 400 |
| J-R | Revision-node format, checkpoint/suffix/quota integration | J6; O3 | P7 | 400 |
| J7 | Immutable source adapter, pinned sealed-plus-C mapping/lifetimes | J-R; P8; #910 | P9 | 350 |
| J8 | Canonical #781 flush, representation CAS and later suffix | J7; #781; P7 | P10 | 400 |
| J-G | Revision-aware guarded trim/old-root reclamation fixtures | J8; J-R; P11 machinery | P11 | 400 |
| J9 | Independent-process/cut/recovery/receipt conformance | J-G; P12–P13; ADR-0071 S12 | P14 | 400 |
| J10 | Full byte/latency/index/replay/growth proof and public contract | J9; #911 | P15–P16 | 350 |

J-E implements the selected O1 profile, not an assumption that A was approved. P6 owns segment/inventory
bytes; J6 integrates its machinery. P7 owns checkpoint bytes, with J-R adding approved revision roots after
replay works. J7 exposes P9 sources only after P8. J8 owns the P10 flush integration; J-G alone integrates
P11 revision-aware reclamation after both P7 and P10. Later P12–P14 conformance still gates query release.
P2 framing fixtures can use opaque codec vectors; no codec or physical segment format is invented by them.
