# ADR-0072 — Commit-log encoding for small keyed commits

Status: **Accepted** (2026-12-07; owner decision). Design only for [#905](https://github.com/vig-os/tessera/issues/905).
Completes the payload hand-off in [ADR-0070 D1/D4](0070-global-atomic-query-cuts.md); uses
[ADR-0069](0069-keyed-collection-provider.md) for reads and
[ADR-0071](0071-query-memory-and-verified-spill.md) for reservations and universally encrypted spill.
Owner decisions (2026-12-07): O1-A, O2-A, O3-A and budget option B are binding; see the decision record below.
ADR acceptance still awaits review; implementation gates verify these decisions rather than await new rulings.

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
review those formats under P6 before shipping. D3 is the owner-accepted ADR-0070 P2 framing hand-off; implementation
remains owned by that protocol. This hand-off leaves no row-payload choice to P2.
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
reference it from the authoritative checkpoint/state. A row frame carries lineage, epoch and table ID only;
that tuple resolves exactly one immutable schema_hash. Schema/catalog rebinding always changes epoch.
Missing catalog bytes/hash mismatch refuse, never fetch an ambient schema by name. Schema changes require a
whole-version transition and fresh epoch; no implicit widening or type-dependent feature fallback.

### Exact metadata and payload grammar

The codec returns `(metadata, payload, request_id, frame_kind)`; it never appends, syncs or publishes.
Metadata is the following concatenation; payload is the groups' checks and operations in metadata order,
then mutation bodies in metadata order, then exactly `receipt_length` opaque caller bytes.

| Metadata field, in order | Encoding |
|---|---|
| Codec | u8 = 1 |
| Original request digest | Abort only: 32 bytes; absent in Txn |
| Group count G, mutation count U, receipt length R | u32 each |
| G group descriptors | Grammar below |
| U mutation descriptors | u8 opcode, text ref name (empty only for registration) |

A group descriptor is `lineage_uuid[16] || table_id:u32 || replacement_epoch:u64 ||
cas_mode:u8 || [CAS state] || check_count:u32 || operation_count:u32`. Groups are unique and sorted by
unsigned UUID bytes, then numeric table ID. Every table of one lineage declares the same epoch/CAS mode/state.
CAS mode 0 is **no collection precondition**; it carries no CAS state. CAS mode 1 carries `State` below.
The mandatory epoch guard also fixes the catalog schema; it does not check unrelated keys or flushes.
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
Bool is exactly one 0/1 value byte; `str` is `u32 byte_length || UTF-8 bytes` (cell limit 8 MiB). These are the
current supported
`ColumnData` scalar types; unsupported types refuse before append and need a versioned extension.
Bytes under NULL are omitted. Cross-arch stability is a property of identical typed input bits, not native layout.

Key is the concatenation of **all** key cells, including their presence bytes, in catalog key-column order.
Codec 1 permits only non-nullable integer/bool/string key columns: catalog installation, preparation and replay
all enforce that rule and refuse NULL key cells. A nullable composite key is refused, never encoded by omitting
a component. Thus `(NULL,x)` cannot alias `(x,NULL)`. Floats are allowed as values, not keys in this version.
Define `key_hash = BLAKE3("tessera-key-v1\0" || lineage_uuid || table_id:u32 || schema_hash || Key)`.
Byte equality must agree with #780 key equality; an incompatible accepted #780 contract blocks J3, not an
implicit second key interpretation. Full Key bytes define index order/equality; key_hash remains a scoped
revision-token commitment, not an index locator.

## D2 — CAS, revision scope and exact state transitions

The following CAS/retention semantics implement **decided O2-A/O3-A**, not optional safety modes.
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

Under decided O3-A, the revision index stores the full Key, last_change and operation state for every key
changed in the epoch, including tombstones. It is checkpoint metadata outside sealed row schemas. Each collection
checkpoint entry carries exactly `{epoch, revision_through, tables}` for revisions: string u64 epoch/coverage,
and tables sorted by numeric table ID. A table descriptor is
`{table_id, page_hash, stored_length, key_id, level, entries}`: integers are decimal strings, page_hash is lowercase
`blake3:<64 hex>`. At checkpoint K the pages cover revisions through K; the verified journal suffix supplies
later changes. Checkpoint/source descriptors retain both roots and suffixes; schema catalogs stay immutable.
Empty revision tables are omitted from tables; never encode a null/zero-hash root or a zero-entry descriptor.
Replace/creation starts with tables=[] even if the sealed baseline has rows. Nonempty revision tables remain
present after logical deletes because tombstones are retained. Represent/flush preserves their revisions. Journal
trim requires a durable
checkpoint with equivalent revisions, tombstones and outcomes, plus protected roots for retained sources.

### Sorted revision pages and page-hash directory (budget option B)

Use per-table sorted entry pages, target **4,096 stored bytes**, including nonce/tag, not a Merkle Patricia tree.
Page plaintext
has a 12-byte header `version:u8=1 || kind:u8 || level:u16 || table_id:u32 || count:u32`, then exactly count
entries, with no padding, stored node_hash or trailing bytes. Kind 0 is a data page, level 0; kind 1 is a
directory page, level >=1, whose children all have level-1. Context is domain UUID, lineage UUID, epoch and
table ID from the retained checkpoint descriptor, never inferred from a page's own claims.

| Page entry | Exact bytes |
|---|---|
| Data | `Key || last_change:u64 || operation:u8` (0/1/2); Key is schema-delimited, no extra length |
| Directory | `first_Key || page_hash[32] || stored_length:u32 || key_id:u32`; first_Key is the child's minimum Key |

Data keys and directory fences are strictly increasing in unsigned encoded-Key byte order. Directory fences
partition disjoint ranges; a child ends before the next fence. An omitted empty revision table has no root; a
nonempty data
page has at least one entry. The table descriptor entries count is total indexed keys, not physical row count.
Full Key bytes are retained; key_hash collision handling is unnecessary for lookup. Typed keys/schema validation
still apply.

Every stored page is `nonce[24] || ciphertext || tag[16]` using XChaCha20-Poly1305, with a fresh nonce and the
recoverable domain key named by **that page's parent entry** (or table descriptor for a root), not by the
checkpoint envelope's current key. Use nonzero u32 domain-local key IDs, encoded as decimal strings in JCS.
The durable protected key registry binds each ID permanently to an immutable resolver reference/key identity;
IDs are monotonically allocated and never reused, even after retirement; overflow refuses rotation. Frame
segment descriptors use the same IDs as string u32s. Enroll/recover the registry before publishing any reference.
Let `page_context = domain_uuid || lineage_uuid || epoch:u64 || table_id:u32 || level:u16 || key_id:u32`.
AEAD associated data is `"tessera-revision-page-aead-v1\0" || page_context`.
`page_hash = BLAKE3("tessera-revision-page-v1\0" || page_context || stored_page_bytes)` is computed while
writing ciphertext and is also its immutable storage locator. It is stored only in the parent directory or
checkpoint table descriptor, never appended to the page itself. There is **one AEAD per page**, including
directory pages. No plaintext-key hashes/fences leak through filenames or unencrypted directory files.
The verified checkpoint digest binds the encrypted revision descriptor and hence the complete page-hash directory.

**Checkpoint split rules; no retained-page merge.** Outside publication, stream-merge old revisions with the
suffix through K, keeping the highest-C revision per Key and every tombstone. Assign insertions by the old
fences (before the first fence goes to its first leaf during rebuild); copy each affected old leaf independently,
reusing all unchanged pages and their original page_hash/length/key_id. An unchanged root descriptor retains
its original key_id too, even when the new checkpoint envelope uses a different key.

Repeated updates keep the same Key/last_change/state widths; entries never disappear during an epoch, so no
ordinary leaf shrinks and no retained-page merge is performed. On overflow, split that leaf's sorted entries
to the 4 KiB stored target without splitting an entry. Rebalance an under-half-full final **new output** page
with its new left neighbor at a valid boundary minimizing byte imbalance (ties choose the earlier boundary).
Build from an empty index by the same fill/final-pair rules. Directory fence changes can shorten entries;
copy the affected directory path but do not opportunistically merge retained directory pages. During new
output construction require at least two children per directory page: a final singleton is redistributed,
or packed with the preceding pair as one oversized three-child page when wide fences require it. A lone
root child collapses to that child. Apply the same deterministic boundary rules to new directory output.
No key revision is removed; epoch replacement retires the old tree under existing root/lease protection.

The plaintext page layout is deterministic given the old directory and covered operations, not independent
of checkpoint history. Fresh nonces make newly encrypted stored bytes non-deterministic; unchanged pages
reuse their exact original ciphertext without re-encryption. Neither changes canonical sealed bytes or answers.

A single wide data entry gets its own oversized page. Directory pages must combine at least two children
unless they are a collapsed root, even if two wide fences exceed the target; otherwise wide keys could prevent
tree-height reduction. Enforce Key <=8 MiB, stored page <=32 MiB, directory level <=64, and at most 4,096 catalog
tables per collection as unmeasured engineering limits. Pages remain bounded/streamable under ADR-0071 grants;
a required indivisible buffer that cannot fit returns its typed allocation error. Check quotas/lengths/counts
before allocation, never split a key, silently drop an entry or repeatedly partition until it fits.

**Lookup/integrity.** Resolve the table root from the checkpoint-bound revision descriptor (<=1 MiB metadata,
accounted before retention), including its root key_id. An omitted table needs no page read and means baseline
last_change 0. At each verified directory binary-search the last fence <= requested Key. Before its first
fence, no child/leaf is read: return no indexed revision, then consult baseline row visibility separately.
If the root itself is a leaf, read/verify that root and search it. Otherwise read only the selected child,
using its own key_id and keeping the next fence as an exclusive upper bound. First compare actual stored length and
BLAKE3 against the **parent's expected** page_hash;
then resolve the exact parent-named key_id and authenticate/decrypt under that context before parsing keys.
A missing referenced ID/key returns `JournalKeyUnavailable { key_id, source }`; never try the active key,
return baseline revision 0, or skip the page. Recovery likewise refuses when a required frame/checkpoint key
is missing; a lazy lookup/query fails before using a page whose key cannot be resolved. Validate header, count,
level, first fence, strict key ordering, range upper bound and exact byte consumption. A leaf is searched for
the full Key; absence from the revision index means baseline last_change 0, not logical row absence. Overlay
later journal revisions from the same cut. Wrong hash/context/AEAD, missing child or invalid structure refuses
the lookup/query; never skip a page or use a checksum found beside swapped bytes as its own trust anchor.
Bounded reads use the verified buffers, avoiding verify-then-reread. Directory pages scale logarithmically;
all frames/pages actually consumed are verified, not a claim to have scanned unread pages.

Page-copy and directory updates occur **at checkpoint time off the publication path**. Row publication appends
only its one journal record and updates prepared/accounted immutable suffix descriptors; no durable page/index
sync per row, no path-copying a revision tree under the writer lock. Checkpoint prepares changed pages/directories
and all objects durably, then P7 publishes/syncs the new roots with prepared resources; an unchanged page can
be reused. Publication checks the original key/CAS conditions and epoch against newest state without rewriting
caller bytes or retrying. Old pages remain charged/reachable until all checkpoint/source roots release them;
P11 reclaims them under the existing GC protocol. Storage is O(distinct changed keys plus tombstones and
retained versions), not O(repeated commits) or constant total disk. Reserve finite revision-byte/file quotas
and workspace before append/maintenance; exhaustion returns `RevisionCapacityExceeded`, never revision expiry.
P15 measures page-copy amplification, directory lookup, spill and whole-session cost rather than assuming flatness.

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
durable row outbox. Under decided O1-A, encrypt intent bodies/descriptors too; the outer pointer commits
ciphertext only. Registration errors retain ADR-0070's unknown/exit/recovery behavior. P15 includes this maintenance
cost.

For Txn, compute the request digest as
`BLAKE3("tessera-request-v1\0" || domain_uuid || client_uuid || request_number:u64 || metadata || payload)`.
Txn stores no request digest field: recovery recomputes it from the decoded frame. Preparation/in-flight state,
retained outcomes and internal.pending still retain it for conflict/uncertainty resolution. It excludes assigned
C, nonces, predecessor and segment context, so publication does not mutate the digested request.
Abort only stores the original request's 32-byte digest after codec 1, then G=U=R=0 and empty payload. Abort
consumes the original client's request ID, not the coordinator's; never recompute a digest of the abort itself.
ADR-0070 D3a preserves outcome/high-water state and refuses a later Txn for a consumed ID. Checkpoint-covered
records are boundary-checked; duplicate IDs being replayed after that boundary are corruption, not skipped.
Application derivation keys and `built_from` remain declared row data, not an invented artifact identity.

## D3 — Accepted ADR-0070 P2 amendment: framing, bounds and byte budget

ADR-0070 **P2 owns framing**. The following is the owner-accepted ADR-0070 P2 amendment; implementation belongs
to that protocol. This payload ADR introduces no second frame writer.
P2 receives immutable codec bytes/request ID/kind, checks the prepared digest/CAS, assigns C and forms a
compact frame. Domain and logical segment UUIDs live once in the verified segment descriptor, together with
its permitted frame version, key ID, first C and predecessor full record digest. This **immutable logical**
descriptor excludes physical filenames/generations, closing lengths and terminal digests: inventory updates
and fresh-inode copying must not change its hash or invalidate copied ciphertext. Its canonical JCS object is
`{version:1,domain,segment,frame_version:2,key_id,first_c,predecessor}`: UUIDs are canonical lowercase text,
first_c a string u64, predecessor a lowercase hash, key_id a nonzero string u32 from the domain key registry. Hash
its bytes with
`BLAKE3("tessera-journal-segment-v1\0" || descriptor_bytes)`. ADR-0070 P6 owns durable header/inventory
encoding and maps this fixed descriptor to physical generations/closed ranges.
Let `context = domain_uuid[16] || segment_uuid[16] || segment_descriptor_hash[32]`; its hash is inventory-bound. The
predecessor is the previous full 32-byte record
digest, or the descriptor's starting predecessor. Neither UUID nor predecessor is repeated per frame.

| Header fields, in order | Encoding |
|---|---|
| Magic | 8 ASCII bytes `TSRAJNL1` |
| Frame version, kind, reserved | u16 = 2 encrypted; u8 = 0 Txn / 1 Abort; u8 = 0 |
| C | u64 |
| Client UUID, request number | 16 bytes; u64 |
| Metadata length M, stored payload length P | u32 M/P |

There are **52 field bytes**. Header digest is the **first 16 bytes** of
`BLAKE3("tessera-domain-header-v1\0" || context || predecessor[32] || header_fields[52])`.
Complete header is 68 bytes; frame is `header_fields || header_digest[16] || metadata[M] || stored_payload[P]
|| record_digest[32]`, fixed overhead **100 bytes**. The full 32-byte trailing record digest is
`BLAKE3("tessera-domain-frame-v1\0" || context || predecessor || complete_header || metadata || stored_payload)`.
That full digest, never the truncated header digest, chains the next frame and anchors admitted born commitments.
Genesis C=1 has zero predecessor; later segments/checkpoints bind their expected next C and predecessor.

Read the fixed header and verify its digest before trusting M/P for allocation, EOF classification or frame
boundaries. A complete bad header always refuses, including an ACKed final frame whose corrupted lengths point
past EOF. The 128-bit header check targets **random corruption**, with accidental undetected alteration
probability about 2^-128 for a changed header/context. It is not a MAC or an authentication/security boundary.
XChaCha20-Poly1305 authenticates encrypted frame contents and context, and the full 256-bit record chain plus
checkpoint/token commitments binds exact stored bytes. No protection against an authorized malicious writer
who can rewrite all trusted roots is claimed. Header truncation does not truncate these cryptographic anchors.
Active-tail rollback/truncation by a writer with file access, including enlarging P and recomputing the header
check to make an acknowledged final frame look torn, is out of scope; these commitments are not a rollback
guarantee (ADR-0070 D4's writer threat boundary).

O1-A requires encryption: version 2, M=0, stored payload `nonce[24] || ciphertext || tag[16]`, encrypting
`codec_metadata || codec_payload`. AEAD associated data is
`"tessera-domain-aead-v1\0" || context || predecessor[32] || complete_header[68]`.
The decrypted codec counts delimit metadata/payload; parse with finite bounds. Unknown versions or descriptor
mismatch refuse; there is no plaintext publication profile or fallback. Fresh CSPRNG nonces must not repeat
under a key; RNG/key-access failure refuses before append.

**Accepted metadata exposure — owner confirmed at acceptance (2026-12-07):** every non-ciphertext frame field
is public: magic, frame version, record kind byte (Txn/Abort), reserved byte, C, client UUID, request number,
M, P, header digest, nonce, AEAD tag and full record digest. The public logical segment descriptor exposes
version, domain UUID, segment UUID, frame_version, key_id, first_c and predecessor; its descriptor hash and
inventory's physical generations/closed lengths/ciphertext commitments are public routing metadata too.
Checkpoint/intent envelope key IDs, nonces/tags, stored lengths and ciphertext locators have the same exposure.
The owner explicitly confirmed these disclosures, including record-kind/client correlation. Rows, receipts, schemas, revision fences and page key IDs within
encrypted parent/root descriptors stay encrypted. Public hashes commit ciphertext/context, not plaintext key
values. The explicit field list is covered by the acceptance decision linked below.

**Overhead derivation, not measurement.** For one collection/table, mode 0, no checks/mutations, empty receipt:
Txn metadata `1+3*4=13`, group `16+4+8+1+4+4=37`, fixed frame 100, AEAD nonce/tag 40. The #911 probe's raw
row is 358 bytes (8+1+1+8+40+300); six presence bytes, two **u32** string lengths and one op add 15, so each
operation is 373 bytes, key stored once. Encrypted Txn frame is **`190+373*n`**: 563 bytes for one row,
37,490 bytes for 100 rows, versus 358 and 35,800 raw. Abort adds its original digest; it is not silently charged
as a Txn. A receipt adds R; a revision check repeats its Key plus 17; mode 1 adds 56 per group.

For N=100,000 unique u64 keys, each revision data entry is `9+8+1=18` bytes. A 12-byte page header and
40-byte nonce/tag leave 4,044 entry bytes per 4 KiB stored target: 224 entries/page, hence 447 data pages.
Final-pair balancing changes entry counts, not page count or bytes: **`18*N + 52*447 = 1,823,244`** encrypted
bytes, including every page header, nonce and tag. Each directory entry is now `9+32+4+4=49` bytes,
including child key_id; at most 82 fit. Level 1 needs 6 pages for 447 entries: `49*447+52*6=22,215` bytes.
The level-2 root has 6 entries: `49*6+52=346` bytes. Complete encrypted data-plus-directory index is
**1,845,805 bytes**. There is no stored node_hash or omitted page-hash directory/key-ID overhead.
Root descriptors/checkpoint/key-registry costs are added below.

Take registration at C=1, creation at C=2 (epoch 2), one table, then a first checkpoint bulk-filled from
the row journal with no old retained roots. At T=100,000 one-row commits through C=100,002, row journal is
56,300,000 bytes. At T=1,000 hundred-row commits through C=1,002, it is 37,490,000 bytes. In both cases index
N=100,000 has the bytes above. Let Q
be the exact JCS revision descriptor with epoch 2 and one table descriptor: table_id 1, root page_hash of the
usual 71-character hash spelling, stored_length 346, key_id 1, level 2, entries 100000. Q is 221 and 219 bytes.
Thus stored journal+complete index+revision descriptor is **58,146,026** bytes / 35,800,000 raw for one-row
commits: **1.624191x**, leaving **13,453,974** bytes before reaching 2x. The 100-row case is **39,336,024** /
35,800,000, **1.098772x**, leaving **32,263,976** bytes. These are arithmetic, not measurements or release evidence.

All remaining costs S must fit that headroom: registration/creation frames and intents, catalog/key enrollment/registry,
segment descriptors/inventories,
checkpoint field envelopes/encryption, other checkpoint/outcome state, old retained roots/pages, transient
checkpoint outputs and any additional locator metadata. No cost is silently excluded from #911/P15's full
verdict. Filesystem allocation/metadata and peak disk are reported separately too. Wider keys, receipts, checks,
underfilled incremental pages and long-lived cuts change the ratio; the headroom example is not a universal
<=2 proof or permission to relax the budget. P15 measures both unique-key and repeated-update sessions, including
checkpoint/copy/directory costs, to establish compliance on reference hardware before release.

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

A short header prefix means 1..67 bytes at the final active tail, outside trusted committed coverage.
Check each available magic/version/reserved/M byte against its constant (M=0), kind against 0/1 when present,
and each available C byte against the expected next C. Validate any fully present client/request/length field against
its registered identity/next-number rules and finite bounds; partial unknown fields cannot yet be checked.
Once all **52 field bytes** exist, compute the expected header digest from the verified segment context and
predecessor and compare every digest byte actually present. Any mismatch refuses. Such an incomplete prefix
never certifies or applies a commit; unchecked unknown-field fragments can only be discarded outside committed
coverage. A complete 68-byte header with a bad digest always refuses before M/P-based EOF decisions.
Only after that check may a genuinely incomplete final body outside required coverage be excluded. Trusted
checkpoint/closed-segment ranges always override tail exclusion. Empty EOF has no frame, not a fabricated prefix.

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

## Owner decisions (2026-12-07)

The owner selected [O1-A/O2-A/O3-A](https://github.com/vig-os/tessera/pull/1163#issuecomment-7486139297)
and then [budget option B](https://github.com/vig-os/tessera/pull/1163#issuecomment-7487429018) before acceptance.
The owner then [accepted revision 4 at 670bb26f](https://github.com/vig-os/tessera/pull/1163#issuecomment-7498634102).
Acceptance confirms the complete D3 plaintext metadata list, retention of keys by ID until explicit retirement
and operator responsibility for external backup keys, the compact framing hand-off to ADR-0070 P2, and the
1.62x budget as a derived figure until P15 measures it. These are decided requirements, not open approval gates.

### O1-A — Encrypt the journal with a recoverable per-domain key

Use XChaCha20-Poly1305 for every journal frame, revision/data-directory page, sensitive catalog/checkpoint and
maintenance intent, independent of sensitivity tags. Configure a protected, recoverable domain-key resolver;
raw keys never live in repository metadata. Initialization durably binds its domain/key ID; startup must
retrieve the matching 256-bit key or return `JournalKeyUnavailable`, never fall back to plaintext. J-E proves
key recovery after coordinator loss, protected memory and missing/wrong-key refusal. Rotate the active write
key only at a durable segment/checkpoint boundary after its new ID binding is durable. Newly written frames,
pages and checkpoint envelopes use that ID; reused pages are **never re-encrypted by rotation** and retain
their original parent-named key_id. Mixed-key directories are valid: a K2-encrypted parent may name K1 children.
J-E/Directory-integrity must rotate at K2 and successfully read a page reused from K1, including an unchanged
K1 root beneath a K2 checkpoint. Removing K1 must produce the typed missing-key refusal, not a current-key try.

Retain old keys **by ID** while any live data/directory page, frame/segment, checkpoint envelope, maintenance
intent, prepared object or retained snapshot/export/pin references them. Key retirement is explicit maintenance:
rewrite/compact the last referencing pages under the active key, durably publish their replacement roots,
and let old roots/leases drain and P11 reclaim old pages and trim obsolete frames.
A page-level retirement rewrite re-encrypts the same plaintext under the active key, producing a new hash,
then copies the ancestor path to a new root and checkpoint; transient bytes consume budget headroom.
A rewrite alone does not
retire a key when an old cut still retains those bytes. Under the fenced writer and exclusive GC protocol,
verify the complete live-root graph has no references to the ID, then persist retirement metadata before the
resolver may retire its key material. Remaining references return `KeyStillReferenced`; unverifiable roots or
missing keys refuse retirement rather than assume zero references. Never retire an active write key or reuse
its ID. External unregistered backups require the operator's separate key-retention policy; retirement must
not claim their continued recoverability. No automatic age-based key deletion is introduced.

This durable recoverability differs from ADR-0071's ephemeral spill keys; temporary spill keeps its protocol.
Costs include AEAD, key enrollment/registry/recovery/rotation and retained key material; the owner confirmed
this lifecycle and D3's enumerated metadata exposure at acceptance.

### O2-A — Mode 0 row commits, optional mode 1

Row-only commits use mode 0 plus optional per-key checks and mandatory epoch/catalog binding; mode 1 remains
available for caller-chosen collection CAS. Replace/Forget/Represent retain their mandatory CAS contracts.
J3/J4/P3–P4 test independent-key concurrency, same-key conflict and whole-version invalidation under this
**decided** policy, with immutable request bytes and no hidden retry or coordinator-filled expectations.

### O3-A — Whole-epoch revisions with quotas

Keep every changed key's revision/tombstone for the whole epoch, with finite storage quotas and no implicit
expiry. J-R1/J-R2/P7 and J-G/P11 must prove checkpoint/trim/restart equivalence and `RevisionCapacityExceeded` before
unsafe publication. Budget option B replaces the costly node format with encrypted sorted pages and a bound
directory; D3 includes their bytes. The owner changed the representation, **not** the <=2 budget or revision
semantics. Remaining costs include retained old pages, checkpoint copying, quota refusals and full lifetime
key/backup management. P15 measures full-cost compliance; no constant-total-disk or measured-latency claim.

There is no unresolved O1–O3 decision. Kit D61/durability-tag/acquisition decisions stay with kit. ADR-0069/0071
are unchanged; ADR-0070 carries the minimal framing/P2 amendment note authorized for this same PR.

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
**Consequence:** budget option B derives about 1.62x for the specified unique one-row encrypted workload,
including the sorted index, complete directory and per-reference key IDs. It supersedes the rejected node-format
failure;
it does not replace P15's full-cost test. Receipts/checks/wide keys, underfilled pages, held old roots and
maintenance consume the stated headroom. No profile is advertised budget-compliant without that evidence.

One row commit has one journal sync across collections/receipt; group commit stays #798 and acknowledges only
synced whole transactions. No latency result for this codec is claimed. #911/P15 measures preparation, encode,
sequencer wait, append/sync/publication, end-to-end ack, replay memory/time, index/flush/checkpoint costs, staged
bytes and syscalls. Use 1/100/10,000-row shapes, single/concurrent writers, receipts/checks and group commit;
record quiet reference hardware/filesystem/load/configuration. Keep the probe's three-trial median p50/rate,
worst p99 and first/last-tenth <=1.2 interpretation explicit. Measure growth at both 1 and 100 rows, with unique
keys and repeated updates, and include page/directory copying plus maintenance/amortized catalog/key overhead.
Publish commands/raw verdicts in the performance book. Codecs, catalogs and revision indexes reserve/account memory
under ADR-0071; spill is
encrypted/verified, and no spill-manager acquisition, scratch write or new memory grant occurs under writer lock.

## Conformance and ordered implementation plan (list only; do not file)

Each implementation gate first fails before its code and passes afterward; no runtime proof is claimed here.

| Gate | Required result |
|---|---|
| Codec | Cross-arch goldens, nullable composite rejection, special float bits, schema/catalog/version refusal |
| Concurrency | Different-key mode-0 commits both succeed; same-key checks one succeeds; mode-1 conflict explicit |
| Replacement | Import/set_ref/same-hash swap/forget-recreate invalidate old key revisions; stale preparation refuses |
| Revision lifetime | ABA checks survive page split/copy and checkpoint/trim/restart; quota refusal |
| Directory integrity | Rotate at K2; reused K1 page/root reads; missing K1 refuses; tampered IDs/hashes/AEAD fail |
| Key retirement | Live pages/frames/old cuts keep keys; rewrite/compact plus guarded reclaim permits retirement |
| Tail | ACKed final frame M/P flips and bad header digests refuse before EOF classification |
| Tail truncation | Check every available known header byte/digest prefix; zero/garbage tails refuse |
| Publication | Atomic rows/receipt; duplicate/aborted IDs refuse; registration/restart bootstrap |
| Recovery/flush | EIO fatal exit/fresh-inode republication; later suffix/old cuts survive; sealed bytes match batch |
| Resources | Oversize typed refusal/sealed-object route; collision/quota/spill oracle; P15 full budget verdict |

Every row below is a reviewed commit <=400 changed lines, including tests/docs. Propose **P2a/P2b/P2c**
for J1/J2/J3 as separate prerequisites of P2's own capped framing work in the PR body. J1–J6, J-E and J-R1/J-R2
are private codec/publication/recovery/checkpoint work within ADR-0070's P1–P7 single-PR landing unit.
J6 completes its P6 integration **before** J-R2's P7 integration. J7 onward is later P9–P16 work, not part of
that landing claim. Decided O1-A/O2-A/O3-A conformance gates release; no incomplete layout-4 path ships.

| Step | Change | Dependencies | ADR-0070 hand-off | Cap |
|---|---|---|---|---|
| J1 | Metadata/catalog references, digest/limits and rejection goldens | P1 domain identity | P2a -> P2 | 350 |
| J2 | Scalar/key bytes, byte ordering and bounded cross-arch fixtures | J1 | P2b -> P2 | 400 |
| J3 | Operation/check/receipt codec and exact mutations | J2; #780/#781; decided O2-A | P2c -> P2–P3 | 400 |
| J4 | Key epochs/CAS, registration/internal IDs and concurrency | J3; P3; decided O2-A/O3-A | P4 | 400 |
| J-E | Per-ID keys; K2/K1 reuse, missing-key and retirement fixtures | J3; decided O1-A | P6 prerequisite | 400 |
| J5 | Prepared catalog/reservation integration; no public source adapter | J4; ADR-0071 S1–S7 | P5 | 400 |
| J6 | Replay/header/tail/EIO/registration/duplicate-ID integration | J5; J-E; P6 machinery | P6 | 400 |
| J-R1 | Page/directory codec, per-reference key IDs and verified lookup | J6; decided O3-A | P7 prerequisite | 400 |
| J-R2 | Rebuild/splits, reuse/rotation, checkpoint/suffix/quota integration | J-R1; P7 machinery | P7 | 400 |
| J7 | Immutable source adapter, pinned sealed-plus-C mapping/lifetimes | J-R2; P8; #910 | P9 | 350 |
| J8 | Canonical #781 flush, representation CAS and later suffix | J7; #781; P7 | P10 | 400 |
| J-G | Revision-aware guarded trim/old-root reclamation fixtures | J8; J-R2; P11 machinery | P11 | 400 |
| J9 | Independent-process/cut/recovery/receipt conformance | J-G; P12–P13; ADR-0071 S12 | P14 | 400 |
| J10 | Full byte/latency/index/replay/growth proof and public contract | J9; #911 | P15–P16 | 350 |

J-E implements decided O1-A with per-ID recovery/retirement and K2-read-reused-K1 tests; exposure was confirmed at acceptance.
P6 owns segment/inventory
bytes; J6 integrates its machinery. P7 owns checkpoint bytes; J-R2 adds revision roots after J-R1 page/lookup
verification and J6 replay. J7 exposes P9 sources only after P8. J8 owns the P10 flush integration; J-G alone
integrates
P11 revision-aware reclamation after both P7 and P10. Later P12–P14 conformance still gates query release.
P2 framing fixtures can use opaque codec vectors; no codec or physical segment format is invented by them.

J-E tests key selection/rotation/retirement with opaque envelope/reference fixtures; J-R1/J-R2 then exercise
the real page codec, lookup and checkpoint reuse end to end. This keeps J-E independent of its later page
integration prerequisites while requiring rotate-at-K2/read-reused-K1 in both conformance layers.
