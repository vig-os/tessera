//! # tessera-io — bytes on disk for Tessera
//!
//! `tessera-core` owns the format/spine (manifest, identity, hashing) with no I/O. This crate
//! owns the **`.tsra` container** (a STORED zip64 archive, ADR-0022) and the **read path** —
//! built first, before the write engine, so the format is never reader-hostile. The streaming
//! write engine (P3 / S17) lands here later.

pub mod accumulate;
pub mod array;
pub mod blob;
pub mod chunk_index;
#[cfg(feature = "cloud")]
pub mod cloud;
pub mod collection;
pub mod config;
pub mod conformance;
pub mod container;
mod durable;
pub mod multiblock;
/// Shared injective filesystem-name encoding, also used by core collection layouts.
pub use tessera_core::names;
pub mod oci;
mod parallel;
pub mod provenance;
pub mod range;
#[cfg(feature = "cloud")]
pub mod registry;
pub mod repo;
pub mod scan;
pub mod sign;
pub mod stored;
pub mod stream;
pub mod table;
// Test-only tracing setup (#356). PRIVATE and `cfg(test)` — it installs a global tracing
// subscriber, which must never be reachable from a release build or from a downstream crate. The
// regression test in `tests/` compiles this same file directly via `#[path]` rather than going
// through the public API; see that file for why.
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod test_trace;
pub mod worm;
pub mod write;

pub use accumulate::{TableMultiBlockSink, TableStreamWriter};
pub use array::{decode, decode_subset, encode, ArrayData};
pub use blob::{blob_block, spec_of as blob_spec_of};
#[cfg(feature = "cloud")]
pub use cloud::{open_url, ObjectStoreReader, TAIL_PREFETCH};
pub use collection::{
    prefix_layout, retention_mode, to_oci_index, to_rocrate, OCI_INDEX_MEDIA_TYPE,
};
pub use config::{parse_byte_size, WriteConfig, DEFAULT_RAM_BUDGET};
pub use container::{
    add_aux_members, pack, pack_dir, pack_streaming, pack_streaming_verified, read_claimed_id,
    read_manifest_unverified, unpack, verify_payloads_parallel, write_aux_members, AuxMember,
    BlockPayload, Reader, AUX_PREFIX, AUX_PROVENANCE_ENTRY, AUX_SIGNATURES_PREFIX, MIMETYPE,
};
pub use multiblock::{ColumnBlockIter, LogicalTableView};
pub use provenance::{
    read_provenance, stamp_ingest_provenance, IngestProvenance, ProvenanceOptions,
    ENV_SKIP_PROVENANCE,
};
pub use range::CountingReader;
#[cfg(feature = "cloud")]
pub use registry::{pull as registry_pull, push as registry_push};
pub use repo::{
    lineage_file_name, ref_file_name, GcReport, HistoryEdge, HistoryEntry, LogEntry, NewMember,
    RefNamespace, Repository, MAX_LINEAGE_FILE_NAME, MAX_REF_FILE_NAME,
};
pub use sign::{has_embedded_signature, sign_tsra, sign_tsra_sidecar, verify_tsra};
// The deprecated job keeps its crate-root path until it is removed; its callers still get the
// deprecation warning at their call sites.
#[allow(deprecated)]
pub use stream::table_job_streaming;
pub use stream::{
    array_job, table_job, table_job_from_fragments, EncodeJob, OpenTable, SequencedOptions,
    SequencedStats, SequencedTable, StagedEncodeJob, StagedEncodedBlock, StreamStats, StreamWindow,
    StreamWriter, MAX_STALL_TIMEOUT,
};
pub use table::{
    block_count, block_name, block_partition, partition_blocks, ColumnData, TableData, BLOCK_ROWS,
};
pub use write::{BlockStaging, Lane, StagedBlock, WriteSession};
