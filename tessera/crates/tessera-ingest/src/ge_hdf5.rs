//! HDF5 file-lock hazard: vendored libhdf5 opens descriptors without O_CLOEXEC.
//! A subprocess inherits any open HDF5 file and retains its exclusive lock even
//! after the parent closes it. Never launch a child in tests sharing this process.
//! The `hdf5-no-spawn` flake check (`scripts/check-hdf5-no-spawn.py`) enforces
//! this for tessera-ingest and CLI unit tests; see #1041 and #1043.
//!
//! GE-HDF5 vendor-raw ingest (#208) — read GE Discovery MI Gen2 listmode coincidence events
//! (an HDF5 **compound** dataset, row-major) into a Tessera `listmode` product, **transposing to
//! columnar** on the way in (the fd5 #193 fix: a single-column projection on a row-major compound
//! costs a full-table read; Vortex columns don't). Lossless: native dtypes preserved.
//!
//! **Generic compound reader (#222).** [`read_compound`] / [`stream_compound`] handle ANY HDF5
//! compound dataset by introspecting the on-disk datatype descriptor — there are no per-record
//! structs (the old hardcoded `Rec2p`/`Rec3p` + per-record decoders are gone). Per-field scalar and
//! fixed-array members fan out to flat columns via the same naming rule the old hardcoded readers
//! used (`name` → `name`; `name[k]` → `name_0..name_{k-1}`), in declared field order, so output
//! tables are byte-identical to the old code for the GE 2-photon (`events_2p`) and 3-photon
//! (`events_3p`) records. New record layouts (singles, coin_*p, future vendor compounds) read with
//! zero new code.
//!
//! The 3-photon record (verified via `h5ls -v` on real DUPLET data): `ms` u32 (timestamp), `id[3]`
//! u16 (crystal ids), `en[3]` f32 (energies), `vtx[3]` f32 (vertex), `lt` f32 (o-Ps lifetime) — 38
//! B/record. The 2-photon record (verified via `h5dump -H` on real DUPLET data — a *different*
//! member set): `ms` u32 · `en[2]` f32 · `ax[2]` u8 · `tx[2]` u16 · `vtx[3]` f32 — 30 B/record.
//! libhdf5 is found via pkg-config (see flake.nix; HDF5_DIR unset).
//!
//! **Memory ceiling:** [`read_compound`] reads the *whole* compound dataset into RAM, then encodes
//! one table block — fine for moderate acquisitions, but a multi-GB `events_2p` (~10⁸ rows) needs a
//! bounded-memory, row-group-streaming path: that's [`stream_compound`] (ADR-0026 §3).

use hdf5::types::{CompoundField, CompoundType, FloatSize, IntSize, TypeDescriptor};
use hdf5::Dataset;
use hdf5_metno as hdf5;
use hdf5_metno_sys::h5::hsize_t;
use hdf5_metno_sys::h5d::{H5Dget_type, H5Dread};
use hdf5_metno_sys::h5i::hid_t;
use hdf5_metno_sys::h5p::H5P_DEFAULT;
use hdf5_metno_sys::h5s::{
    H5Sclose, H5Screate_simple, H5Sselect_hyperslab, H5S_ALL, H5S_SELECT_SET,
};
use hdf5_metno_sys::h5t::H5Tclose;
use tessera_core::block::table::{Column, TableSpec};
use tessera_core::manifest::Manifest;
use tessera_core::{Error, ProductBuilder, Result};
use tessera_io::table::{self, ColumnData, TableData};
use tessera_io::BlockPayload;

fn he(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("ge-hdf5: {e}"))
}

/// Get the [`CompoundType`] descriptor of a compound dataset (the per-field offset/type table the
/// generic reader slices columns through). Returns an error if the dataset isn't a compound.
fn compound_descriptor(ds: &Dataset) -> Result<CompoundType> {
    let dt = ds.dtype().map_err(he)?;
    match dt.to_descriptor().map_err(he)? {
        TypeDescriptor::Compound(c) => Ok(c),
        other => Err(he(format!(
            "dataset datatype is not a compound (got {other})"
        ))),
    }
}

/// The fd5 numpy-style dtype code for a *scalar* [`TypeDescriptor`] member — the integer/float widths
/// `ColumnData` represents natively. Other shapes (bool/enum/strings/refs/nested compounds) are
/// rejected with an actionable error rather than silently dropped.
fn scalar_numpy_code(ty: &TypeDescriptor) -> Result<&'static str> {
    match ty {
        TypeDescriptor::Integer(IntSize::U1) => Ok("i1"),
        TypeDescriptor::Integer(IntSize::U2) => Ok("i2"),
        TypeDescriptor::Integer(IntSize::U4) => Ok("i4"),
        TypeDescriptor::Integer(IntSize::U8) => Ok("i8"),
        TypeDescriptor::Unsigned(IntSize::U1) => Ok("u1"),
        TypeDescriptor::Unsigned(IntSize::U2) => Ok("u2"),
        TypeDescriptor::Unsigned(IntSize::U4) => Ok("u4"),
        TypeDescriptor::Unsigned(IntSize::U8) => Ok("u8"),
        TypeDescriptor::Float(FloatSize::U4) => Ok("f4"),
        TypeDescriptor::Float(FloatSize::U8) => Ok("f8"),
        other => Err(he(format!(
            "compound field has unsupported scalar type {other} \
             (only i1/i2/i4/i8 u1/u2/u4/u8 f4/f8 — and fixed arrays of those — are decoded)"
        ))),
    }
}

/// Build an empty [`ColumnData`] of the dtype named by a numpy code (the slab accumulator).
fn empty_for(code: &str) -> Result<ColumnData> {
    Ok(match code {
        "i1" => ColumnData::I8(Vec::new()),
        "i2" => ColumnData::I16(Vec::new()),
        "i4" => ColumnData::I32(Vec::new()),
        "i8" => ColumnData::I64(Vec::new()),
        "u1" => ColumnData::U8(Vec::new()),
        "u2" => ColumnData::U16(Vec::new()),
        "u4" => ColumnData::U32(Vec::new()),
        "u8" => ColumnData::U64(Vec::new()),
        "f4" => ColumnData::F32(Vec::new()),
        "f8" => ColumnData::F64(Vec::new()),
        other => Err(he(format!("internal: unknown numpy code '{other}'")))?,
    })
}

/// The flat column schema (name + numpy code) implied by a compound descriptor's declared field
/// order — scalar `field` keeps its name; fixed-array `field[k]` explodes to `field_0..field_{k-1}`.
/// This is the SSoT for the columns the generic reader produces (the same as the existing per-record
/// transposes, byte-identical for the GE 2p/3p layouts).
fn compound_column_schema(c: &CompoundType) -> Result<Vec<(String, &'static str)>> {
    // Field declaration order = increasing `index`; HDF5 returns members in declared order, but be
    // defensive against shuffled inputs (the descriptor exposes both `index` and physical offset).
    let mut fields: Vec<&CompoundField> = c.fields.iter().collect();
    fields.sort_by_key(|f| f.index);
    let mut schema = Vec::with_capacity(fields.len());
    for f in fields {
        match &f.ty {
            TypeDescriptor::FixedArray(inner, n) => {
                let code = scalar_numpy_code(inner)?;
                for k in 0..*n {
                    schema.push((format!("{}_{k}", f.name), code));
                }
            }
            ty => schema.push((f.name.clone(), scalar_numpy_code(ty)?)),
        }
    }
    Ok(schema)
}

/// Decode `n_rows` of a row-major compound buffer (`bytes` == `n_rows * compound.size` bytes,
/// laid out per the on-disk datatype) into flat columns — scalar fields read with `from_le_bytes`,
/// fixed-array fields explode to `name_0..` columns. The byte layout is the file datatype's, so
/// `bytes` must come from an **identity-typed** H5Dread (file_type == memory_type), as both
/// [`read_compound`] and [`stream_compound`] arrange.
///
/// Endianness: GE listmode is little-endian (verified on the DUPLET corpus); the descriptor doesn't
/// expose per-field byte-order in the public API, so we parse LE. Native x86_64 / aarch64 are LE,
/// so this also matches what the old `read_raw::<RecXp>` path produced — guaranteed by the
/// byte-identical proof tests below.
fn slab_to_columns(bytes: &[u8], c: &CompoundType, n_rows: usize) -> Result<TableData> {
    let rec = c.size;
    if rec.checked_mul(n_rows) != Some(bytes.len()) {
        return Err(he(format!(
            "slab byte len {} != n_rows {n_rows} * record {rec}",
            bytes.len()
        )));
    }
    let mut fields: Vec<&CompoundField> = c.fields.iter().collect();
    fields.sort_by_key(|f| f.index);

    let schema = compound_column_schema(c)?;
    let mut cols: Vec<ColumnData> = schema
        .iter()
        .map(|(_, code)| empty_for(code))
        .collect::<Result<_>>()?;
    for col in &mut cols {
        col.reserve_exact(n_rows);
    }

    // For each record, walk the field plan and push each (sub-)scalar.
    for r in 0..n_rows {
        let base = r * rec;
        let mut out_idx = 0usize;
        for f in &fields {
            match &f.ty {
                TypeDescriptor::FixedArray(inner, n) => {
                    let elem = inner.size();
                    for k in 0..*n {
                        let off = base + f.offset + k * elem;
                        push_scalar(&mut cols[out_idx], inner, &bytes[off..off + elem])?;
                        out_idx += 1;
                    }
                }
                ty => {
                    let off = base + f.offset;
                    let sz = ty.size();
                    push_scalar(&mut cols[out_idx], ty, &bytes[off..off + sz])?;
                    out_idx += 1;
                }
            }
        }
    }

    Ok(schema.into_iter().map(|(n, _)| n).zip(cols).collect())
}

/// Decode one LE scalar from `b` (exactly `ty.size()` bytes) and push onto `col` — the inner loop
/// of [`slab_to_columns`]. Width mismatches between `col` and `ty` indicate an internal logic bug
/// (the column was allocated from the same descriptor), so they're an `Error::Invalid` rather than a
/// panic.
fn push_scalar(col: &mut ColumnData, ty: &TypeDescriptor, b: &[u8]) -> Result<()> {
    macro_rules! le {
        ($t:ty, $b:expr) => {
            <$t>::from_le_bytes(<[u8; std::mem::size_of::<$t>()]>::try_from($b).map_err(he)?)
        };
    }
    match (col, ty) {
        (ColumnData::I8(v), TypeDescriptor::Integer(IntSize::U1)) => v.push(b[0] as i8),
        (ColumnData::I16(v), TypeDescriptor::Integer(IntSize::U2)) => v.push(le!(i16, b)),
        (ColumnData::I32(v), TypeDescriptor::Integer(IntSize::U4)) => v.push(le!(i32, b)),
        (ColumnData::I64(v), TypeDescriptor::Integer(IntSize::U8)) => v.push(le!(i64, b)),
        (ColumnData::U8(v), TypeDescriptor::Unsigned(IntSize::U1)) => v.push(b[0]),
        (ColumnData::U16(v), TypeDescriptor::Unsigned(IntSize::U2)) => v.push(le!(u16, b)),
        (ColumnData::U32(v), TypeDescriptor::Unsigned(IntSize::U4)) => v.push(le!(u32, b)),
        (ColumnData::U64(v), TypeDescriptor::Unsigned(IntSize::U8)) => v.push(le!(u64, b)),
        (ColumnData::F32(v), TypeDescriptor::Float(FloatSize::U4)) => v.push(le!(f32, b)),
        (ColumnData::F64(v), TypeDescriptor::Float(FloatSize::U8)) => v.push(le!(f64, b)),
        (c, t) => {
            return Err(he(format!(
                "internal: column dtype {} doesn't match field type {t}",
                c.numpy_code()
            )))
        }
    }
    Ok(())
}

/// RAII guard that closes a libhdf5 hid_t via the given `close` function on drop — keeps the FFI
/// blocks below exception-safe even though no Rust panics cross the boundary (any error path simply
/// drops the guard and the resource is released). The close itself runs under hdf5-metno's global
/// reentrant lock (see [`Drop`]), so a guard may be dropped **outside** the `sync()` block that
/// created its id and the close is still serialized against concurrent libhdf5 calls.
struct H5Id {
    id: hid_t,
    close: unsafe extern "C" fn(hid_t) -> i32,
}
impl Drop for H5Id {
    fn drop(&mut self) {
        if self.id > 0 {
            // SAFETY: `id` is a libhdf5 identifier we own (from H5Dget_type / H5Dget_space /
            // H5Screate_simple); `close` matches its kind. The close runs inside `hdf5::sync::sync`
            // — hdf5-metno's process-global **reentrant** lock (`pub` but `#[doc(hidden)]`; the
            // intentional escape hatch its own `h5call!`/`h5lock!` macros use) — so it can't race a
            // concurrent libhdf5 call on another thread (libhdf5 is built non-thread-safe), and
            // reentrancy makes it safe even when this drops inside an enclosing `sync()` block.
            // Failures are ignored: Drop can't propagate, worst case a brief id leak on a bad file.
            hdf5::sync::sync(|| unsafe {
                let _ = (self.close)(self.id);
            });
        }
    }
}

/// Read the whole compound dataset (any record layout) and transpose to flat Tessera columns —
/// the generic-reader entry point. Fixed-array members fan out as `name_0..name_{N-1}`; scalar
/// members keep their name. Column ORDER == the compound's declared field order, so the output is
/// **byte-identical** to the old hardcoded GE 2p/3p paths (and to any future record type added).
pub fn read_compound(path: &std::path::Path, dataset: &str) -> Result<TableData> {
    let file = hdf5::File::open(path).map_err(he)?;
    let ds = file.dataset(dataset).map_err(he)?;
    let c = compound_descriptor(&ds)?;
    let n = ds.shape().first().copied().unwrap_or(0);
    let mut buf = vec![0u8; n.checked_mul(c.size).ok_or_else(|| he("read overflow"))?];

    // SAFETY: `ds.id()` is a live HDF5 dataset id (held alive by `ds`); H5Dget_type yields a fresh
    // type id we own (closed by the RAII guard); we pass that same type id for both memory and file
    // type so HDF5 does an identity-byte memcpy (no conversion). H5S_ALL for both spaces reads every
    // row. `buf.len()` == `n * compound.size`, so the destination is exactly the right size. The
    // whole FFI block runs under `hdf5::sync::sync()` — the same recursive mutex hdf5-metno wraps
    // its own h5call! / h5lock! macros with — so our raw calls can't race with concurrent
    // hdf5-metno operations on other threads (libhdf5 isn't thread-safe by default).
    hdf5::sync::sync(|| -> Result<()> {
        unsafe {
            let dt_id = H5Dget_type(ds.id());
            if dt_id < 0 {
                return Err(he("H5Dget_type failed"));
            }
            let _dt = H5Id {
                id: dt_id,
                close: H5Tclose,
            };
            let rc = H5Dread(
                ds.id(),
                dt_id,
                H5S_ALL,
                H5S_ALL,
                H5P_DEFAULT,
                buf.as_mut_ptr().cast(),
            );
            if rc < 0 {
                return Err(he("H5Dread failed"));
            }
        }
        Ok(())
    })?;

    slab_to_columns(&buf, &c, n)
}

/// Default row-slab for streaming reads — rows pulled per HDF5 hyperslab (the bounded-memory unit).
pub const STREAM_SLAB_ROWS: usize = crate::spec::DEFAULT_SLAB_ROWS;

/// Soft ceiling on one streaming slab's transient read buffer (#325): it bounds how many WHOLE
/// chunks are swallowed per `H5Dread`, but it is **not** a hard cap on the buffer.
///
/// [`chunk_aligned_slab`] never returns less than one chunk, so on a dataset whose single chunk
/// exceeds this value the slab is that chunk and the buffer exceeds the ceiling. Peak transient
/// footprint of a slab is therefore about `2 x max(MAX_SLAB_BYTES, chunk_bytes)` — the raw `buf`
/// and the decoded columns from [`slab_to_columns`] are both live across the `sink` call. That is
/// honest rather than tight: sub-chunk reads cannot lower it, because libhdf5 materialises the
/// whole chunk regardless (see [`chunk_aligned_slab`]).
///
/// The alternative was to leave the slab small and instead enlarge libhdf5's per-dataset chunk
/// cache (`H5Pset_chunk_cache` on the dataset-access plist), which fixes the same re-inflation.
/// Alignment was chosen because it needs **no new FFI** — the cache route means another raw
/// `hdf5-metno-sys` plist call on top of the existing unsafe block — and costs the same memory:
/// a cache big enough to stop the re-reads has to hold a chunk too.
const MAX_SLAB_BYTES: usize = 64 << 20;

/// Round a requested slab up to a whole number of dataset **chunks** (#325).
///
/// libhdf5 must materialise an ENTIRE chunk to serve any row inside it (for a compressed dataset
/// that means inflating it), and the default per-dataset chunk cache is **1 MiB** — far smaller
/// than one chunk of a real acquisition. So a slab covering a *fraction* of a chunk makes libhdf5
/// re-read and re-inflate that whole chunk once per slab: at the default 65,536-row slab against a
/// 1,048,576-row chunk that is 16 passes over every chunk, which is exactly the streaming-vs-batch
/// gap #325 measured (batch issues one bulk read, so each chunk is touched once).
///
/// Reading LESS than a whole chunk therefore never saves work — the chunk is paid for either way —
/// so one chunk is the natural minimum unit, and [`MAX_SLAB_BYTES`] caps how many we take above
/// that. A **contiguous** (unchunked) dataset has no such quantum and keeps the caller's request.
fn chunk_aligned_slab(chunk_rows: Option<usize>, slab_rows: usize, row_bytes: usize) -> usize {
    let slab_rows = slab_rows.max(1);
    // `0` is not a legal chunk edge, but guard rather than divide by it.
    let Some(chunk) = chunk_rows.filter(|c| *c > 0) else {
        return slab_rows;
    };
    let cap_rows = (MAX_SLAB_BYTES / row_bytes.max(1)).max(1);
    // Whole chunks that fit under the cap — but never fewer than one, since a partial chunk costs
    // the same read and then pays for it again on the next slab.
    let max_chunks = (cap_rows / chunk).max(1);
    let wanted_chunks = slab_rows.div_ceil(chunk).max(1);
    wanted_chunks.min(max_chunks).saturating_mul(chunk)
}

/// Stream any compound dataset in bounded-memory **row-slabs** (ADR-0026 §3): read `slab_rows`
/// records at a time via an HDF5 hyperslab, decode each slab to columns with [`slab_to_columns`],
/// and feed `sink` — never holding more than one slab in RAM. `slab_rows` clamps to ≥ 1. Same
/// per-slab decoder as the whole-file [`read_compound`] → identical columns when row-aligned, so
/// streaming-then-concatenate equals the whole-file table (proved by the byte-identical tests).
pub fn stream_compound(
    path: &std::path::Path,
    dataset: &str,
    slab_rows: usize,
    mut sink: impl FnMut(TableData) -> Result<()>,
) -> Result<()> {
    let file = hdf5::File::open(path).map_err(he)?;
    let ds = file.dataset(dataset).map_err(he)?;
    let c = compound_descriptor(&ds)?;
    let n = ds.shape().first().copied().unwrap_or(0);
    // #325: align the slab to the dataset's chunking, or a compressed vendor table re-inflates every
    // chunk once per sub-chunk slab (measured 4× slower than the batch path before this).
    let slab = chunk_aligned_slab(
        ds.chunk().as_deref().and_then(|c| c.first().copied()),
        slab_rows,
        c.size,
    );

    // Acquire libhdf5 type + file-space ids once (under `sync()`); they're reused for every slab.
    let (dt_id, file_space_id) = hdf5::sync::sync(|| -> Result<(hid_t, hid_t)> {
        // SAFETY: the dataset id is live (held by `ds`). H5Dget_type returns a fresh file-type id we
        // own, and H5Dget_space a fresh dataspace id we own — both released by the H5Id RAII guards
        // below. On the get-space error path we close the already-acquired type id before returning.
        unsafe {
            let dt_id = H5Dget_type(ds.id());
            if dt_id < 0 {
                return Err(he("H5Dget_type failed"));
            }
            let file_space_id = hdf5_metno_sys::h5d::H5Dget_space(ds.id());
            if file_space_id < 0 {
                hdf5_metno_sys::h5t::H5Tclose(dt_id);
                return Err(he("H5Dget_space failed"));
            }
            Ok((dt_id, file_space_id))
        }
    })?;
    // These two guards outlive the acquisition `sync()` block and drop at function return (after the
    // slab loop) — that's sound because `H5Id::drop` re-takes the reentrant lock itself, so the
    // H5Tclose/H5Sclose are serialized against concurrent libhdf5 calls regardless of drop site.
    let _dt = H5Id {
        id: dt_id,
        close: H5Tclose,
    };
    let _fs = H5Id {
        id: file_space_id,
        close: H5Sclose,
    };

    let mut start = 0usize;
    while start < n {
        let end = (start + slab).min(n);
        let count = end - start;
        let mut buf = vec![
            0u8;
            count
                .checked_mul(c.size)
                .ok_or_else(|| he("read overflow"))?
        ];

        // SAFETY: `dt_id` and `file_space_id` are alive (RAII guards); each iteration creates a
        // fresh memory dataspace matching `count` rows (rank 1) and closes it before exit; the
        // identity-typed H5Dread copies exactly `count * compound.size` bytes verbatim into `buf`
        // (whose len matches). The whole FFI block runs under hdf5-metno's recursive mutex.
        hdf5::sync::sync(|| -> Result<()> {
            let start_h = [u64::try_from(start).map_err(he)? as hsize_t];
            let count_h = [u64::try_from(count).map_err(he)? as hsize_t];
            unsafe {
                let rc = H5Sselect_hyperslab(
                    file_space_id,
                    H5S_SELECT_SET,
                    start_h.as_ptr(),
                    std::ptr::null(),
                    count_h.as_ptr(),
                    std::ptr::null(),
                );
                if rc < 0 {
                    return Err(he("H5Sselect_hyperslab failed"));
                }
                let mem_space_id = H5Screate_simple(1, count_h.as_ptr(), std::ptr::null());
                if mem_space_id < 0 {
                    return Err(he("H5Screate_simple failed"));
                }
                let _ms = H5Id {
                    id: mem_space_id,
                    close: H5Sclose,
                };
                let rc = H5Dread(
                    ds.id(),
                    dt_id,
                    mem_space_id,
                    file_space_id,
                    H5P_DEFAULT,
                    buf.as_mut_ptr().cast(),
                );
                if rc < 0 {
                    return Err(he("H5Dread failed"));
                }
            }
            Ok(())
        })?;

        let slab_cols = slab_to_columns(&buf, &c, count)?;
        sink(slab_cols)?;
        start = end;
    }

    Ok(())
}

/// Build a `Vec<Column>` (name + numpy code) for the compound dataset — the schema half of the
/// generic reader, used to construct a [`TableSpec`] without materialising the table. Cheap: opens
/// the dataset, reads its datatype descriptor, closes.
pub fn compound_columns(path: &std::path::Path, dataset: &str) -> Result<Vec<Column>> {
    let file = hdf5::File::open(path).map_err(he)?;
    let ds = file.dataset(dataset).map_err(he)?;
    let c = compound_descriptor(&ds)?;
    Ok(compound_column_schema(&c)?
        .into_iter()
        .map(|(name, code)| Column {
            name,
            dtype: code.into(),
            codec: None,
            ..Default::default()
        })
        .collect())
}

// ── Opt-in GEDDF dictionary transform (#307 column annotation + #310 quantization) ──────────
// The vendor HDF5 carries no per-column units/descriptions, and stores reconstructed quantities as
// float32 with ~3 orders of magnitude more precision than the measurement holds (#310 benchmark).
// This transform is OPT-IN (default off → byte-identical output, so the corpus/manifest_hash
// invariant is untouched): it annotates columns from the embedded domain-owner dictionary and, when
// `quantize`, requantizes float columns to int16 at the physical resolution (physical = raw × scale).

/// One column's entry in the embedded GEDDF dictionary (`docs/dictionaries/…toml`). Unknown keys
/// (`dtype`, `vocabulary`, `_tentative`, `_conflict`, `quantize_dtype`) are ignored by serde.
#[derive(serde::Deserialize)]
struct DictCol {
    #[serde(default)]
    short_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    unit: Option<String>,
    /// Fixed-point scale for the int16 quantization: physical = raw × `quantize_scale`.
    #[serde(default)]
    quantize_scale: Option<f64>,
}

type GeDict = std::collections::BTreeMap<String, std::collections::BTreeMap<String, DictCol>>;

/// Parse the embedded GEDDF listmode column dictionary once. Panics only if the in-tree TOML is
/// malformed — an invariant guarded by the `geddf_dictionary_parses` test.
fn geddf_dict() -> &'static GeDict {
    static DICT: std::sync::OnceLock<GeDict> = std::sync::OnceLock::new();
    DICT.get_or_init(|| {
        toml::from_str(include_str!(
            "../../../docs/dictionaries/ge-discovery-mi-listmode.toml"
        ))
        .expect("embedded GEDDF dictionary is valid TOML")
    })
}

/// Map an HDF5 dataset name (or block prefix) to its dictionary group: `events_2p`/`events_3p` →
/// `events`, `coin_2p`/`coin_3p` → `coin`, else the leaf name itself (`singles`, `time_markers`,
/// `coin_counters`, …). A path-qualified dataset (`/proc_data/events_3p`) is stripped to its leaf
/// first (#331) — otherwise annotation/quantization silently no-op'd on nested HDF5 layouts.
fn dataset_group(name: &str) -> &str {
    let leaf = name.rsplit('/').next().unwrap_or(name);
    if leaf.starts_with("events") {
        "events"
    } else if leaf.starts_with("coin_2p") || leaf.starts_with("coin_3p") || leaf == "coin" {
        "coin"
    } else {
        leaf
    }
}

/// Annotate an already-built column list from the GEDDF dictionary for `group`
/// (`short_name`/`description`/`unit`) — the annotation half of [`apply_geddf_dictionary`], reused by
/// the streaming and batch-non-quantize paths (which build columns without requantizing). Leaves
/// `dtype`/`scale`/`codec` untouched, and never overwrites an already-set annotation. Unknown groups
/// or columns pass through unchanged (open-world).
pub fn annotate_columns(group: &str, columns: &mut [Column]) {
    let group = dataset_group(group);
    let Some(dict) = geddf_dict().get(group) else {
        return;
    };
    for c in columns.iter_mut() {
        if let Some(m) = dict.get(base_field(&c.name)) {
            if c.short_name.is_none() {
                c.short_name = m.short_name.clone();
            }
            if c.description.is_none() {
                c.description = m.description.clone();
            }
            if c.unit.is_none() {
                c.unit = m.unit.clone();
            }
        }
    }
}

/// The dictionary base field for an exploded column: `en_0` → `en`, `vtx_2` → `vtx`; scalar and
/// non-numeric-suffixed names (`ms`, `lt_corr`, `n_singles`) pass through unchanged.
fn base_field(col: &str) -> &str {
    if let Some(i) = col.rfind('_') {
        if i > 0 && col[i + 1..].chars().all(|ch| ch.is_ascii_digit()) {
            return &col[..i];
        }
    }
    col
}

/// Opt-in transform: annotate `data`'s columns from the GEDDF dictionary for `group`, and — when
/// `quantize` — requantize float columns to int16 at the dictionary's `quantize_scale` (physical =
/// raw × scale). Float columns with any non-finite value (e.g. the mostly-NaN `lt_corr`) are left as
/// float and only annotated — int16 has no NaN. Returns the annotated [`Column`] schema for the
/// (possibly requantized) `data`; call BEFORE sealing so payload and manifest reflect the transform.
pub fn apply_geddf_dictionary(group: &str, data: &mut TableData, quantize: bool) -> Vec<Column> {
    let group = dataset_group(group);
    let dict = geddf_dict().get(group);
    let mut columns = Vec::with_capacity(data.len());
    for (name, col) in data.iter_mut() {
        let meta = dict.and_then(|g| g.get(base_field(name)));
        let mut scale: Option<f64> = None;
        if quantize {
            if let (ColumnData::F32(v), Some(qs)) = (&*col, meta.and_then(|m| m.quantize_scale)) {
                if v.iter().all(|x| x.is_finite()) {
                    let q: Vec<i16> = v
                        .iter()
                        .map(|x| {
                            (*x as f64 / qs)
                                .round()
                                .clamp(i16::MIN as f64, i16::MAX as f64)
                                as i16
                        })
                        .collect();
                    *col = ColumnData::I16(q);
                    scale = Some(qs);
                }
            }
        }
        let mut c = Column::new(name.clone(), col.numpy_code());
        c.scale = scale;
        columns.push(c);
    }
    // Unit/description/short_name from the dictionary — the same annotation the non-quantize paths use.
    annotate_columns(group, &mut columns);
    columns
}

/// Read a GE listmode 3-photon dataset (default name `events_3p`) and transpose to flat Tessera
/// columns: `ms` (u4) · `id_0..2` (u2) · `en_0..2` (f4) · `vtx_0..2` (f4) · `lt` (f4). Thin GE-named
/// alias for [`read_compound`] — the actual decode is generic.
pub fn read_events_3p(path: &std::path::Path, dataset: &str) -> Result<TableData> {
    read_compound(path, dataset)
}

/// Read a GE listmode 2-photon dataset (default name `events_2p`) and transpose to flat Tessera
/// columns: `ms` (u4) · `en_0..1` (f4) · `ax_0..1` (u1) · `tx_0..1` (u2) · `vtx_0..2` (f4). Thin
/// GE-named alias for [`read_compound`] — the actual decode is generic.
pub fn read_events_2p(path: &std::path::Path, dataset: &str) -> Result<TableData> {
    read_compound(path, dataset)
}

/// Stream a GE 2-photon dataset in bounded-memory row-slabs (the >RAM path). Thin alias for the
/// generic [`stream_compound`].
pub fn stream_events_2p(
    path: &std::path::Path,
    dataset: &str,
    slab_rows: usize,
    sink: impl FnMut(TableData) -> Result<()>,
) -> Result<()> {
    stream_compound(path, dataset, slab_rows, sink)
}

/// Everything the streaming listmode path must stamp on its [`tessera_io::WriteSession`] **before
/// the first block commits** (ADR-0058). Bundled into one struct rather than five more positional
/// arguments because the streaming writer has no post-build re-seal hook: a `.tsra` is written once,
/// straight to disk, so anything that must ride `manifest_hash` has to be declared up-front.
///
/// The metadata tiers are held separately, never pre-merged, so the backend can layer them in
/// ascending precedence (`inherited` < the product's own default < `metadata`) — a value inherited
/// from a parent must never clobber a product-own default.
#[derive(Debug, Default, Clone, Copy)]
pub struct StreamProvenance<'a> {
    /// Schema-flagged identity inherited from the `derived_from` parents (ADR-0058 §5) — the
    /// lowest-precedence metadata tier.
    pub inherited: Option<&'a std::collections::BTreeMap<String, serde_json::Value>>,
    /// The parents' first-class `study` grouping key, when this product declares none of its own.
    pub inherited_study: Option<&'a str>,
    /// The spec's `[product.metadata]` — the highest-precedence tier; an explicit operator value
    /// wins over both the inherited identity and the product's own default.
    pub metadata: Option<&'a std::collections::BTreeMap<String, serde_json::Value>>,
    /// The spec's `[product.generation]` recipe (ADR-0058 §2) — *how* this product was made.
    pub generation: Option<&'a tessera_core::Generation>,
    /// The spec's `[product.producer]` identity (ADR-0058 §1) — *who/what* made it.
    pub producer: Option<&'a tessera_core::Producer>,
}

/// Bounded-memory, **multi-block** ingest of a GE 2-photon dataset → sealed `listmode` product
/// (ADR-0026 §3/§4): stream the HDF5 in row-slabs through a [`tessera_io::TableMultiBlockSink`]
/// (≈ one slab on read + ≈ one row-group of buffered rows + per-block worker encode RAM), staging
/// row-group fragments under `stage` and dispatching one parallel encode job per
/// [`tessera_io::BLOCK_ROWS`]-sized block through a [`tessera_io::StreamWriter`] before sealing the
/// final `.tsra` directly to `out`.
///
/// **Determinism gates this satisfies**:
/// - **Worker-count independence**: `workers` affects only encode parallelism; the StreamWriter's
///   ordered committer commits per-block bytes in push order → same data → same `content_hash`.
/// - **Partition-stability**: the per-block split is `BLOCK_ROWS`-sized via the format-SSoT
///   helpers, independent of `slab_rows` / `ram_budget` / `workers`.
/// - **Small-stays-single corpus invariant**: rows ≤ `BLOCK_ROWS` → exactly ONE block named
///   `block_prefix`, byte-identical to the pre-multi-block layout (no corpus regen).
///
/// `cfg` controls worker count + RAM budget for the encode pipeline. `slab_rows` is the HDF5
/// hyperslab read unit (the bounded-memory unit for the READ side, independent of the block
/// partition). `block_prefix` names the on-disk block(s) (default `events` — singles/coin layouts
/// pass their own). `row_index` is the table's `row_index` column (default `ms`). `source_label`
/// overrides the recorded `ingested_from` reference (ADR-0040 PHI hygiene); `None` records the path.
/// `extra_sources` are added AFTER the canonical `ingested_from` edge (the declarative ingest
/// engine threads its `derived_from` + `ingested_via_spec` edges here). Returns the sealed manifest.
#[allow(clippy::too_many_arguments)] // each argument is a distinct, load-bearing piece of context
pub fn stream_to_listmode_product_2p_to_file(
    path: &std::path::Path,
    dataset: &str,
    name: &str,
    timestamp: &str,
    slab_rows: usize,
    stage: &std::path::Path,
    out: &std::path::Path,
    cfg: &tessera_io::WriteConfig,
    block_prefix: &str,
    row_index: &str,
    source_label: Option<&str>,
    extra_sources: &[tessera_core::provenance::Source],
    provenance: &StreamProvenance<'_>,
) -> Result<Manifest> {
    stream_to_listmode_product_2p_to_file_inner(
        path,
        dataset,
        name,
        timestamp,
        slab_rows,
        stage,
        out,
        cfg,
        tessera_io::BLOCK_ROWS as u64,
        block_prefix,
        row_index,
        source_label,
        extra_sources,
        provenance,
    )
}

/// Test-only seam for [`stream_to_listmode_product_2p_to_file`] — same multi-block pipeline, but
/// `block_rows` is configurable so the multi-block partition path can be exercised at small block
/// sizes (production goes through [`stream_to_listmode_product_2p_to_file`], pinned at
/// `BLOCK_ROWS`). `block_rows` MUST be a positive multiple of `ROWS_PER_GROUP` (the sink validates
/// this).
#[cfg(test)]
#[allow(clippy::too_many_arguments)] // test seam mirrors the production fn + block_rows knob
pub fn stream_to_listmode_product_2p_to_file_with_block_rows(
    path: &std::path::Path,
    dataset: &str,
    name: &str,
    timestamp: &str,
    slab_rows: usize,
    stage: &std::path::Path,
    out: &std::path::Path,
    cfg: &tessera_io::WriteConfig,
    block_rows: u64,
) -> Result<Manifest> {
    stream_to_listmode_product_2p_to_file_inner(
        path,
        dataset,
        name,
        timestamp,
        slab_rows,
        stage,
        out,
        cfg,
        block_rows,
        "events",
        "ms",
        None,
        &[],
        &StreamProvenance::default(),
    )
}

/// Default `coincidence_mode` for a GE listmode product (the `listmode` schema requires this field).
/// Prompt coincidence is the dominant GE acquisition mode; it is a valid, correctable default until a
/// follow-up refines it per dataset (2p/3p) and applies spec `[product.metadata]` overrides.
const DEFAULT_COINCIDENCE_MODE: &str = "prompt-coincidence";

#[allow(clippy::too_many_arguments)] // inner mirror of the two public APIs above
fn stream_to_listmode_product_2p_to_file_inner(
    path: &std::path::Path,
    dataset: &str,
    name: &str,
    timestamp: &str,
    slab_rows: usize,
    stage: &std::path::Path,
    out: &std::path::Path,
    cfg: &tessera_io::WriteConfig,
    block_rows: u64,
    block_prefix: &str,
    row_index: &str,
    source_label: Option<&str>,
    extra_sources: &[tessera_core::provenance::Source],
    provenance: &StreamProvenance<'_>,
) -> Result<Manifest> {
    let mut columns = compound_columns(path, dataset)?;
    // #343: annotate the streamed columns (unit/description/short_name) from the GEDDF dictionary so
    // singles/coin (bounded-memory, non-quantized) are self-describing like the batch events tables.
    annotate_columns(dataset, &mut columns);
    // Per-row width × BLOCK_ROWS = the encode-side per-block estimate; feed it to the StreamWriter's
    // ring-depth sizing so the in-flight RAM ceiling tracks `cfg.ram_budget` on wide schemas.
    let row_bytes: u64 = columns
        .iter()
        .map(|c| {
            u64::try_from(tessera_io::ColumnData::dtype_size(&c.dtype).unwrap_or(0)).unwrap_or(0)
        })
        .sum();
    let unit_bytes = block_rows.saturating_mul(row_bytes.max(1));
    let mut ws = tessera_io::WriteSession::create(
        stage,
        "listmode",
        name,
        "GE listmode coincidence events (streamed, multi-block)",
        timestamp,
    )?;
    // Provenance edge is declared on the session before any blocks commit, so it flows into the
    // sealed manifest's hash directly — no post-seal re-build needed. ADR-0040: `source_label` (when
    // given) replaces the full path so a PHI-bearing absolute path never enters the sealed manifest.
    let source_ref = source_label
        .map(str::to_string)
        .unwrap_or_else(|| path.display().to_string());
    ws.add_source(crate::provenance::ingested_from(&[path], source_ref)?)?;
    for s in extra_sources {
        ws.add_source(s.clone())?;
    }
    // Three-tier metadata precedence, mirroring the batch path (inherit_identity → default → spec):
    // apply in ascending priority so `with_field`'s last-write-wins yields spec > product-own > inherited.
    // (1) INHERITED schema-flagged identity from `derived_from` parents (ADR-0058 §5) — lowest, so any
    //     product-own default or explicit spec value below overrides it. `study` is a first-class field.
    if let Some(s) = provenance.inherited_study {
        ws.with_study(s)?;
    }
    for (k, v) in provenance.inherited.into_iter().flatten() {
        ws.with_field(k, v.clone())?;
    }
    // (2) PRODUCT-OWN default coincidence_mode (same as the batch builder) — beats inherited, loses to spec.
    ws.with_field(
        "coincidence_mode",
        serde_json::Value::String(DEFAULT_COINCIDENCE_MODE.to_string()),
    )?;
    // (3) SPEC `[product.metadata]` — highest; an explicit operator value wins over everything. All
    //     three are declared before any block commits, so they flow into the sealed manifest_hash.
    for (k, v) in provenance.metadata.into_iter().flatten() {
        ws.with_field(k, v.clone())?;
    }
    // #416 / ADR-0058 §1/§2: the spec's sealed recipe + producer identity. Declared here, alongside
    // the metadata tiers and for the same reason — the streamed `.tsra` is sealed once with no
    // post-build re-seal hook, so a recipe plumbed any later would be silently dropped.
    if let Some(g) = provenance.generation {
        ws.with_generation(g.clone())?;
    }
    if let Some(pr) = provenance.producer {
        ws.with_producer(pr.clone())?;
    }
    let mut sw = tessera_io::StreamWriter::with_config(ws, cfg, unit_bytes);
    {
        let sink_stage = stage.join("sink");
        let mut sink = tessera_io::TableMultiBlockSink::with_block_rows(
            columns.clone(),
            block_prefix,
            &sink_stage,
            &mut sw,
            block_rows,
        )?
        .with_row_index(row_index);
        // The producer: stream HDF5 hyperslabs into the sink. Each slab is one bounded read; full
        // row-groups spill to durable fragments; per-block partition + dispatch happen at finish().
        stream_compound(path, dataset, slab_rows, |slab| sink.push(slab))?;
        sink.finish()?;
    }
    sw.finish(out)
}

/// Bounded-memory ingest of a GE 2-photon dataset → sealed `listmode` product, returning the
/// in-memory `(Manifest, Vec<BlockPayload>)` pair for callers that prefer the legacy `pack()` flow.
/// Back-compat wrapper around the multi-block streaming path
/// ([`stream_to_listmode_product_2p_to_file`]): seals to a temp `.tsra` under `stage`, opens the
/// result and re-reads every block's bytes via the [`tessera_io::Reader`], then returns the
/// (manifest, payloads) pair. The bytes are identical either way — the only difference is whether
/// you keep them on disk or in RAM.
///
/// **Byte-identical** to the whole-file [`read_events_2p`] → [`to_listmode_product`] path (the
/// canonical row-group grid + multi-block partition are independent of the slab size), but never
/// materialises the whole acquisition during the read.
pub fn stream_to_listmode_product_2p(
    path: &std::path::Path,
    dataset: &str,
    name: &str,
    timestamp: &str,
    slab_rows: usize,
    stage: &std::path::Path,
) -> Result<(Manifest, Vec<BlockPayload>)> {
    let cfg = tessera_io::WriteConfig::for_system();
    let temp = stage.join("__streamed_listmode_2p.tsra");
    let sealed = stream_to_listmode_product_2p_to_file(
        path,
        dataset,
        name,
        timestamp,
        slab_rows,
        stage,
        &temp,
        &cfg,
        "events",
        "ms",
        None,
        &[],
        &StreamProvenance::default(),
    )?;
    // Re-read block bytes from the temp .tsra so callers get the in-memory pair their API expects.
    // Multi-block products may not fit in RAM — callers needing constant-memory should use
    // [`stream_to_listmode_product_2p_to_file`] directly.
    let mut rdr = tessera_io::Reader::open(&temp)?;
    let mut payloads = Vec::with_capacity(sealed.blocks.len());
    for r in &sealed.blocks {
        let bytes = rdr.read_block(&r.name)?;
        payloads.push(BlockPayload::new(r.name.clone(), bytes));
    }
    Ok((sealed, payloads))
}

/// Build a sealed Tessera `listmode` product (Vortex table) from flattened GE columns, with an
/// `ingested_from` provenance edge to the source `.h5`. `block_prefix` names the block(s) (default
/// `events` for the GE 2p/3p layouts; singles/coin compounds pass their own). `row_index` is the
/// table's monotonic-key column (default `ms`).
///
/// Partitions `cols` into [`tessera_io::BLOCK_ROWS`]-sized blocks via the format-SSoT helpers
/// ([`tessera_io::block_count`] + [`tessera_io::block_name`] + [`tessera_io::block_partition`]) — so
/// the per-block split (and therefore `content_hash`), the leaf names `<block_prefix>/0000`, … and
/// their partition markers (ADR-0064) match the streaming path exactly. Small acquisitions
/// (≤ `BLOCK_ROWS`) stay a single block named `block_prefix`, byte-identical to the pre-partition
/// layout under that prefix (no corpus regen for `block_prefix=events`).
///
/// `extra_sources` are appended after the canonical `ingested_from` edge (the declarative ingest
/// engine threads its `derived_from` + `ingested_via_spec` edges here).
pub fn to_listmode_product(
    cols: &TableData,
    name: &str,
    timestamp: &str,
    source: &str,
    block_prefix: &str,
    row_index: &str,
    extra_sources: &[tessera_core::provenance::Source],
) -> Result<(Manifest, Vec<BlockPayload>)> {
    to_listmode_product_partitioned(
        cols,
        name,
        timestamp,
        source,
        tessera_io::BLOCK_ROWS as u64,
        block_prefix,
        row_index,
        extra_sources,
        None,
    )
}

/// Like [`to_listmode_product`], but the caller supplies the sealed column schema — the
/// annotated / requantized `Vec<Column>` from the opt-in GEDDF transform ([`apply_geddf_dictionary`],
/// #310). `columns` MUST match `cols` in count, order, and dtype (the transform guarantees this).
#[allow(clippy::too_many_arguments)]
pub fn to_listmode_product_with_schema(
    cols: &TableData,
    name: &str,
    timestamp: &str,
    source: &str,
    block_prefix: &str,
    row_index: &str,
    extra_sources: &[tessera_core::provenance::Source],
    columns: Vec<Column>,
) -> Result<(Manifest, Vec<BlockPayload>)> {
    to_listmode_product_partitioned(
        cols,
        name,
        timestamp,
        source,
        tessera_io::BLOCK_ROWS as u64,
        block_prefix,
        row_index,
        extra_sources,
        Some(columns),
    )
}

/// Inner partitioned encoder for [`to_listmode_product`] — same logic, but `block_rows` is
/// explicit so unit tests can drive the multi-block path at a small block size (production goes
/// through [`to_listmode_product`], which pins `block_rows = BLOCK_ROWS`).
///
/// Partition is via [`tessera_io::partition_blocks`] + [`tessera_io::block_name`] +
/// [`tessera_io::block_partition`] (the format SSoT): every block carries `block_rows` rows except the
/// trailing one (which may be partial). Above one block the blocks are the marked leaves
/// `<block_prefix>/0000`, `<block_prefix>/0001`, … of one logical table (ADR-0064); one block is the
/// bare `<block_prefix>`.
/// `block_rows == BLOCK_ROWS` is the format invariant — overriding it produces test products,
/// **not** corpus-compatible bytes. `pub(crate)` so no external caller can pass a non-canonical
/// `block_rows`; production goes through [`to_listmode_product`] (pins `BLOCK_ROWS`).
#[allow(clippy::too_many_arguments)] // mirror of to_listmode_product + block_rows test seam
pub(crate) fn to_listmode_product_partitioned(
    cols: &TableData,
    name: &str,
    timestamp: &str,
    source: &str,
    block_rows: u64,
    block_prefix: &str,
    row_index: &str,
    extra_sources: &[tessera_core::provenance::Source],
    // `Some` = caller-supplied sealed column schema (annotated / requantized by the opt-in GEDDF
    // transform, #310); `None` = build it from `cols` (name + dtype only — the byte-identical
    // default). The overriding schema MUST match `cols` in count, order, and dtype.
    column_overrides: Option<Vec<Column>>,
) -> Result<(Manifest, Vec<BlockPayload>)> {
    if block_rows == 0 {
        return Err(he("to_listmode_product: block_rows must be positive"));
    }
    let total_rows = u64::try_from(cols.first().map(|(_, c)| c.len()).unwrap_or(0)).map_err(he)?;
    let columns: Vec<Column> = column_overrides.unwrap_or_else(|| {
        cols.iter()
            .map(|(n, c)| Column {
                name: n.clone(),
                dtype: c.numpy_code().into(),
                codec: None,
                ..Default::default()
            })
            .collect()
    });
    // Partition through the format SSoT — every block carries `block_rows` rows except the trailing
    // one (which may be partial). The same helpers the streamed path uses, so the per-block split
    // matches → identical content_hash for the same `block_rows`.
    let total_blocks = tessera_io::partition_blocks(total_rows, block_rows);
    let block_rows_u = usize::try_from(block_rows)
        .map_err(|e| he(format!("block_rows does not fit usize: {e}")))?;
    let mut b = ProductBuilder::new(
        "listmode",
        name,
        "GE listmode coincidence events",
        timestamp,
    );
    // The `listmode` schema requires `coincidence_mode`. Default to prompt-coincidence — the dominant
    // GE coincidence-listmode acquisition mode — a sensible, valid, correctable value. (Refining it
    // per dataset 2p/3p and applying spec `[product.metadata]` overrides before seal is a tracked
    // follow-up; for now it satisfies the schema contract validate-on-seal now enforces.)
    b.with_field(
        "coincidence_mode",
        serde_json::Value::String(DEFAULT_COINCIDENCE_MODE.to_string()),
    );
    let mut payloads: Vec<BlockPayload> = Vec::with_capacity(total_blocks as usize);
    for blk in 0..total_blocks {
        let start = (blk as usize) * block_rows_u;
        let end = ((blk as usize + 1) * block_rows_u).min(total_rows as usize);
        let rows_in_block = u64::try_from(end - start).map_err(he)?;
        let block_data: TableData = cols
            .iter()
            .map(|(name, c)| (name.clone(), c.slice(start, end)))
            .collect();
        let spec = TableSpec {
            columns: columns.clone(),
            rows: rows_in_block,
            row_index: Some(row_index.to_string()),
            partition: tessera_io::block_partition(blk, total_blocks),
            edition: None,
            codec_profile: None,
        };
        let nm = tessera_io::block_name(block_prefix, blk, total_blocks)?;
        let (block_ref, payload) = table::table_block(&nm, &spec, &block_data)?;
        b.add_block_ref(block_ref);
        payloads.push(payload);
    }
    b.add_source(tessera_core::provenance::Source::new(
        "ingested_from",
        source,
    ));
    for s in extra_sources {
        b.add_source(s.clone());
    }
    let sealed = b.seal()?;
    Ok((sealed, payloads))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdf5::H5Type;
    use tessera_core::block::partition::{check_partitions, marker, table_group, Partition};
    use tessera_core::block::{BlockKind, TableGroup};

    #[test]
    fn geddf_dictionary_parses_and_carries_units_and_scales() {
        let d = geddf_dict();
        assert!(d.contains_key("events") && d.contains_key("singles") && d.contains_key("coin"));
        assert_eq!(d["events"]["en"].unit.as_deref(), Some("keV"));
        assert_eq!(d["events"]["vtx"].unit.as_deref(), Some("mm"));
        assert_eq!(d["events"]["lt"].unit.as_deref(), Some("ns"));
        assert_eq!(d["events"]["en"].quantize_scale, Some(0.1));
        assert_eq!(d["events"]["vtx"].quantize_scale, Some(0.0125));
    }

    #[test]
    fn base_field_strips_only_numeric_array_suffix() {
        assert_eq!(base_field("en_0"), "en");
        assert_eq!(base_field("vtx_2"), "vtx");
        assert_eq!(base_field("ms"), "ms");
        assert_eq!(base_field("lt_corr"), "lt_corr");
        assert_eq!(base_field("n_singles"), "n_singles");
    }

    #[test]
    fn dataset_group_maps_variants() {
        assert_eq!(dataset_group("events_3p"), "events");
        assert_eq!(dataset_group("coin_2p"), "coin");
        assert_eq!(dataset_group("singles"), "singles");
        assert_eq!(dataset_group("time_markers"), "time_markers");
        assert_eq!(dataset_group("coin_counters"), "coin_counters");
        // #331: a path-qualified dataset resolves via its leaf, not the whole path.
        assert_eq!(dataset_group("/proc_data/events_3p"), "events");
        assert_eq!(dataset_group("/proc_data/singles"), "singles");
        assert_eq!(dataset_group("grp/coin_2p"), "coin");
    }

    #[test]
    fn annotate_columns_labels_all_listmode_tables() {
        // #343: the non-quantize paths (streaming singles/coin, batch time-markers/coin-counters)
        // annotate columns from the dictionary — not just the quantized events table.
        let mut singles = vec![
            Column::new("ms", "u4"),
            Column::new("en", "u2"),
            Column::new("td", "u2"),
        ];
        annotate_columns("singles", &mut singles);
        assert_eq!(singles[0].unit.as_deref(), Some("ms"));
        assert_eq!(singles[1].unit.as_deref(), Some("keV"));
        assert_eq!(singles[2].unit.as_deref(), Some("ps"));
        assert!(singles[0]
            .description
            .as_deref()
            .is_some_and(|d| d.contains("timestamp")));

        // coin_counters via a nested path (#331 leaf resolution) still annotates.
        let mut cc = vec![Column::new("cc", "u4")];
        annotate_columns("/proc_data/coin_counters", &mut cc);
        assert!(cc[0].description.is_some(), "coin_counters.cc annotated");

        // Already-set annotation is never clobbered (open-world, non-destructive).
        let mut pre = vec![Column {
            name: "ms".into(),
            dtype: "u4".into(),
            unit: Some("custom".into()),
            ..Default::default()
        }];
        annotate_columns("singles", &mut pre);
        assert_eq!(pre[0].unit.as_deref(), Some("custom"), "existing unit kept");
    }

    #[test]
    fn apply_dictionary_annotates_and_quantizes_events() {
        let mut data: TableData = vec![
            ("ms".into(), ColumnData::U32(vec![1, 2, 3])),
            ("en_0".into(), ColumnData::F32(vec![511.0, 425.5, 650.2])),
            ("vtx_0".into(), ColumnData::F32(vec![100.0, -200.0, 369.5])),
        ];
        let cols = apply_geddf_dictionary("events_3p", &mut data, true);
        // ms: annotated (unit ms), integer column untouched.
        assert_eq!(cols[0].dtype, "u4");
        assert_eq!(cols[0].unit.as_deref(), Some("ms"));
        assert!(cols[0].scale.is_none());
        // en_0: float → int16, scale 0.1, unit keV.
        assert_eq!(cols[1].dtype, "i2");
        assert_eq!(cols[1].unit.as_deref(), Some("keV"));
        assert_eq!(cols[1].scale, Some(0.1));
        match &data[1].1 {
            ColumnData::I16(v) => assert_eq!(v[0], 5110), // round(511.0 / 0.1)
            other => panic!("expected I16, got {other:?}"),
        }
        assert_eq!(cols[2].scale, Some(0.0125)); // vtx
    }

    #[test]
    fn annotate_only_leaves_floats_and_hashes_stable() {
        // Without `quantize`, float columns keep dtype f4 + unit but NO scale (values are physical).
        let mut data: TableData = vec![("en_0".into(), ColumnData::F32(vec![511.0]))];
        let cols = apply_geddf_dictionary("events", &mut data, false);
        assert_eq!(cols[0].dtype, "f4");
        assert_eq!(cols[0].unit.as_deref(), Some("keV"));
        assert!(cols[0].scale.is_none());
    }

    #[test]
    fn quantize_skips_nonfinite_float_columns() {
        // int16 has no NaN — the mostly-NaN `lt_corr` stays float, still annotated.
        let mut data: TableData = vec![("lt".into(), ColumnData::F32(vec![1.0, f32::NAN, 2.0]))];
        let cols = apply_geddf_dictionary("events", &mut data, true);
        assert_eq!(cols[0].dtype, "f4");
        assert!(cols[0].scale.is_none());
        assert_eq!(cols[0].unit.as_deref(), Some("ns"));
    }

    #[test]
    fn quantized_product_seals_annotated_int16_columns() {
        // End-to-end: the opt-in transform's annotated/requantized schema reaches the SEALED
        // manifest's block spec (this is what the `--quantize` ingest path relies on).
        let mut data: TableData = vec![
            ("ms".into(), ColumnData::U32(vec![1, 2])),
            ("en_0".into(), ColumnData::F32(vec![511.0, 425.0])),
            ("lt".into(), ColumnData::F32(vec![1.5, -2.0])),
        ];
        let schema = apply_geddf_dictionary("events_3p", &mut data, true);
        let (m, _payloads) = to_listmode_product_with_schema(
            &data,
            "DP",
            "2024-01-01T00:00:00Z",
            "src.h5",
            "events",
            "ms",
            &[],
            schema,
        )
        .unwrap();
        let cols = m.blocks[0].spec["columns"].as_array().unwrap();
        let col = |name: &str| cols.iter().find(|c| c["name"] == name).unwrap();
        // en_0: float → int16, unit keV, scale 0.1.
        assert_eq!(col("en_0")["dtype"], "i2");
        assert_eq!(col("en_0")["unit"], "keV");
        assert_eq!(col("en_0")["scale"], 0.1);
        // lt: → int16 at 1 ps.
        assert_eq!(col("lt")["dtype"], "i2");
        assert_eq!(col("lt")["scale"], 0.001);
        // ms: integer column untouched, annotated `ms`.
        assert_eq!(col("ms")["dtype"], "u4");
        assert_eq!(col("ms")["unit"], "ms");
        assert!(col("ms").get("scale").is_none());
    }

    // Fixture-write only: writing a synthetic .h5 with a compound dataset legitimately needs a
    // compile-time `H5Type` (the `new_dataset::<T>()` builder is generic). The READER under test
    // (`read_compound` / `stream_compound`) never sees these structs.

    /// GE listmode 3-photon record (`Rec3p`) — fixture-write only, mirrors the on-disk member set.
    #[repr(C)]
    #[derive(H5Type, Clone, Copy)]
    struct Rec3p {
        ms: u32,
        id: [u16; 3],
        en: [f32; 3],
        vtx: [f32; 3],
        lt: f32,
    }

    /// GE listmode 2-photon record (`Rec2p`) — fixture-write only, mirrors the on-disk member set.
    #[repr(C)]
    #[derive(H5Type, Clone, Copy)]
    struct Rec2p {
        ms: u32,
        en: [f32; 2],
        ax: [u8; 2],
        tx: [u16; 2],
        vtx: [f32; 3],
    }

    fn write_synth_3p(path: &std::path::Path, n: usize) {
        let recs: Vec<Rec3p> = (0..n)
            .map(|k| Rec3p {
                ms: k as u32,
                id: [k as u16, k as u16 + 1, k as u16 + 2],
                en: [511.0, 510.0 + k as f32, 512.0],
                vtx: [0.1 * k as f32, 0.2, 0.3],
                lt: 1.5 + k as f32 * 0.01,
            })
            .collect();
        let f = hdf5::File::create(path).unwrap();
        f.new_dataset::<Rec3p>()
            .shape(n)
            .create("events_3p")
            .unwrap()
            .write(&recs)
            .unwrap();
    }

    /// A CHUNKED + deflate-compressed 3p dataset — the layout every real vendor acquisition uses,
    /// and the one that exercises libhdf5's per-chunk read/inflate against the slab size (#325).
    fn write_synth_3p_chunked(path: &std::path::Path, n: usize, chunk_rows: usize, gzip: u8) {
        let recs: Vec<Rec3p> = (0..n)
            .map(|k| Rec3p {
                ms: k as u32,
                // Wrapping, not `+ 1`: this writer is used at row counts far past u16::MAX, where a
                // plain add panics in debug. The values only have to be varied, not meaningful.
                id: [
                    k as u16,
                    (k as u16).wrapping_add(1),
                    (k as u16).wrapping_add(2),
                ],
                en: [511.0, 510.0 + k as f32, 512.0],
                vtx: [0.1 * k as f32, 0.2, 0.3],
                lt: 1.5 + k as f32 * 0.01,
            })
            .collect();
        let f = hdf5::File::create(path).unwrap();
        f.new_dataset::<Rec3p>()
            .shape(n)
            .chunk(chunk_rows.min(n))
            .deflate(gzip)
            .create("events_3p")
            .unwrap()
            .write(&recs)
            .unwrap();
    }

    fn write_synth_2p(path: &std::path::Path, n: usize) {
        let recs: Vec<Rec2p> = (0..n)
            .map(|k| Rec2p {
                ms: k as u32,
                en: [511.0, 510.0 + k as f32],
                ax: [(k % 64) as u8, (k % 32) as u8],
                // wrapping_add keeps the synth fixture safe at large n (the existing tests at
                // n ≤ 5000 still see identical values — no truncation in that range; the multi-block
                // test below exercises n > u16::MAX where the naive `+ 7` would overflow).
                tx: [k as u16, (k as u16).wrapping_add(7)],
                vtx: [0.1 * k as f32, 0.2, 0.3],
            })
            .collect();
        let f = hdf5::File::create(path).unwrap();
        f.new_dataset::<Rec2p>()
            .shape(n)
            .create("events_2p")
            .unwrap()
            .write(&recs)
            .unwrap();
    }

    // The hardcoded transposes from the previous implementation, kept ONLY for the byte-identical
    // ground-truth proof (the new generic reader must match these column-for-column on the GE
    // record layouts the spike fixed in code). Production code no longer carries these — the
    // generic `read_compound` replaces both.

    fn ground_truth_3p(recs: &[Rec3p]) -> TableData {
        let n = recs.len();
        let mut ms = Vec::with_capacity(n);
        let mut id: [Vec<u16>; 3] = Default::default();
        let mut en: [Vec<f32>; 3] = Default::default();
        let mut vtx: [Vec<f32>; 3] = Default::default();
        let mut lt = Vec::with_capacity(n);
        for r in recs {
            ms.push(r.ms);
            lt.push(r.lt);
            for k in 0..3 {
                id[k].push(r.id[k]);
                en[k].push(r.en[k]);
                vtx[k].push(r.vtx[k]);
            }
        }
        let mut cols: TableData = vec![("ms".into(), ColumnData::U32(ms))];
        for (k, v) in id.into_iter().enumerate() {
            cols.push((format!("id_{k}"), ColumnData::U16(v)));
        }
        for (k, v) in en.into_iter().enumerate() {
            cols.push((format!("en_{k}"), ColumnData::F32(v)));
        }
        for (k, v) in vtx.into_iter().enumerate() {
            cols.push((format!("vtx_{k}"), ColumnData::F32(v)));
        }
        cols.push(("lt".into(), ColumnData::F32(lt)));
        cols
    }

    fn ground_truth_2p(recs: &[Rec2p]) -> TableData {
        let n = recs.len();
        let mut ms = Vec::with_capacity(n);
        let mut en: [Vec<f32>; 2] = Default::default();
        let mut ax: [Vec<u8>; 2] = Default::default();
        let mut tx: [Vec<u16>; 2] = Default::default();
        let mut vtx: [Vec<f32>; 3] = Default::default();
        for r in recs {
            ms.push(r.ms);
            for k in 0..2 {
                en[k].push(r.en[k]);
                ax[k].push(r.ax[k]);
                tx[k].push(r.tx[k]);
            }
            for (k, &v) in r.vtx.iter().enumerate() {
                vtx[k].push(v);
            }
        }
        let mut cols: TableData = vec![("ms".into(), ColumnData::U32(ms))];
        for (k, v) in en.into_iter().enumerate() {
            cols.push((format!("en_{k}"), ColumnData::F32(v)));
        }
        for (k, v) in ax.into_iter().enumerate() {
            cols.push((format!("ax_{k}"), ColumnData::U8(v)));
        }
        for (k, v) in tx.into_iter().enumerate() {
            cols.push((format!("tx_{k}"), ColumnData::U16(v)));
        }
        for (k, v) in vtx.into_iter().enumerate() {
            cols.push((format!("vtx_{k}"), ColumnData::F32(v)));
        }
        cols
    }

    #[test]
    fn generic_read_compound_byte_identical_to_hardcoded_2p_and_3p() {
        // #222 column-level byte-identical proof: the generic descriptor-driven reader produces
        // EXACTLY the same TableData (names, dtypes, values, order) as the old hardcoded per-record
        // transposes on the same .h5 fixture — for both the 2p AND 3p compound layouts.
        let dir = tempfile::tempdir().unwrap();

        let h5_3p = dir.path().join("LIST_3p.h5");
        write_synth_3p(&h5_3p, 257); // odd, non-multiple
        let recs_3p: Vec<Rec3p> = (0..257usize)
            .map(|k| Rec3p {
                ms: k as u32,
                id: [k as u16, k as u16 + 1, k as u16 + 2],
                en: [511.0, 510.0 + k as f32, 512.0],
                vtx: [0.1 * k as f32, 0.2, 0.3],
                lt: 1.5 + k as f32 * 0.01,
            })
            .collect();
        let expect_3p = ground_truth_3p(&recs_3p);
        let got_3p = read_compound(&h5_3p, "events_3p").unwrap();
        assert_eq!(got_3p, expect_3p, "generic reader diverged on 3p compound");

        let h5_2p = dir.path().join("LIST_2p.h5");
        write_synth_2p(&h5_2p, 1001);
        let recs_2p: Vec<Rec2p> = (0..1001usize)
            .map(|k| Rec2p {
                ms: k as u32,
                en: [511.0, 510.0 + k as f32],
                ax: [(k % 64) as u8, (k % 32) as u8],
                // matches write_synth_2p's wrapping_add formula (identical for k ≤ u16::MAX-7).
                tx: [k as u16, (k as u16).wrapping_add(7)],
                vtx: [0.1 * k as f32, 0.2, 0.3],
            })
            .collect();
        let expect_2p = ground_truth_2p(&recs_2p);
        let got_2p = read_compound(&h5_2p, "events_2p").unwrap();
        assert_eq!(got_2p, expect_2p, "generic reader diverged on 2p compound");
    }

    /// #325: the slab must round up to whole dataset chunks, because libhdf5 pays for a whole
    /// chunk however little of it you ask for.
    #[test]
    fn chunk_aligned_slab_rounds_up_to_whole_chunks() {
        const ROW: usize = 38; // the 3p record width
        let chunk = 1 << 20; // 1,048,576 rows — a realistic vendor chunk (38 MB at this row width)

        // The default slab is 1/16th of a chunk → snap up to exactly one chunk. That 16× re-inflate
        // is the streaming-vs-batch gap #325 measured.
        assert_eq!(
            chunk_aligned_slab(Some(chunk), STREAM_SLAB_ROWS, ROW),
            chunk
        );
        // Two of THESE chunks is 76 MB, over the cap, so one chunk is the honest answer here.
        assert_eq!(chunk_aligned_slab(Some(chunk), chunk + 1, ROW), chunk);

        // With a chunk small enough that several fit under the cap, a request above one chunk
        // rounds UP to the next whole multiple, never down.
        let small = 1 << 16; // 65,536 rows — 2.5 MB at this row width
        assert_eq!(chunk_aligned_slab(Some(small), small + 1, ROW), 2 * small);
        assert_eq!(chunk_aligned_slab(Some(small), 2 * small, ROW), 2 * small);
        assert_eq!(
            chunk_aligned_slab(Some(small), 3 * small - 1, ROW),
            3 * small
        );

        // A contiguous dataset has no chunk quantum — the caller's request is honoured verbatim.
        assert_eq!(
            chunk_aligned_slab(None, STREAM_SLAB_ROWS, ROW),
            STREAM_SLAB_ROWS
        );
        assert_eq!(chunk_aligned_slab(None, 999, ROW), 999);

        // The byte cap bounds how many chunks we swallow (ADR-0026 stays bounded-memory)...
        let big_req = 1_000 * chunk;
        let aligned = chunk_aligned_slab(Some(chunk), big_req, ROW);
        assert!(
            aligned * ROW <= MAX_SLAB_BYTES,
            "slab {aligned} rows x {ROW} B exceeds the {MAX_SLAB_BYTES} B cap"
        );
        assert_eq!(
            aligned % chunk,
            0,
            "capped slab must still be chunk-aligned"
        );

        // ...except that ONE chunk is always allowed, even when it alone blows the cap: reading
        // less than a chunk cannot cost less, so capping below a chunk would be pure loss.
        let huge = MAX_SLAB_BYTES / ROW * 4;
        assert_eq!(chunk_aligned_slab(Some(huge), 1, ROW), huge);

        // Degenerate inputs must not divide by zero or collapse to a zero-row slab.
        assert_eq!(chunk_aligned_slab(Some(0), 4096, ROW), 4096);
        assert!(chunk_aligned_slab(Some(chunk), 0, 0) >= 1);
    }

    /// #325 correctness gate (no timing — this is the one that runs everywhere): chunk-aligning the
    /// slab changes only HOW MUCH is read per `H5Dread`, never WHAT is produced. Streaming a chunked,
    /// compressed dataset must still concatenate to exactly the bulk read, including when the row
    /// count is not a whole number of chunks (the ragged tail is where an alignment bug would show).
    #[test]
    fn chunked_stream_matches_bulk_read_including_a_ragged_tail() {
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("chunked_3p.h5");
        // 5 chunks + a partial one, so the final slab is deliberately short.
        write_synth_3p_chunked(&h5, 5 * 4096 + 37, 4096, 1);

        let bulk = read_compound(&h5, "events_3p").unwrap();
        // Same accumulation shape as `stream_compound_concatenated_matches_whole_file`.
        let mut acc: Option<TableData> = None;
        stream_compound(&h5, "events_3p", 1000, |slab| {
            match acc.as_mut() {
                None => acc = Some(slab),
                Some(a) => {
                    for (i, (_, c)) in slab.into_iter().enumerate() {
                        a[i].1.extend(&c)?;
                    }
                }
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(
            acc.unwrap(),
            bulk,
            "chunk-aligned streaming changed the data"
        );
    }

    // Keep the opt-in decision in-process. Spawning this test binary from a libtest worker
    // inherits other workers' live HDF5 descriptors: the sec2 driver does not use O_CLOEXEC.
    // A child can then retain an exclusive writer lock after the fixture helper has returned
    // and closed every HDF5 object (#1041). Testing the decision directly avoids that leak.
    fn wall_clock_ratchet_skip(value: Option<&std::ffi::OsStr>) -> Option<&'static str> {
        (value != Some(std::ffi::OsStr::new("1"))).then_some(
            "SKIPPED: wall-clock ratchet requires TESSERA_PERF_RATCHET=1 and reserved CPUs",
        )
    }

    #[test]
    fn wall_clock_ratchet_reports_skip_without_explicit_opt_in() {
        for value in [None, Some("0"), Some("true"), Some("01")] {
            assert_eq!(
                wall_clock_ratchet_skip(value.map(std::ffi::OsStr::new)),
                Some(
                    "SKIPPED: wall-clock ratchet requires TESSERA_PERF_RATCHET=1 and reserved CPUs"
                )
            );
        }
        assert_eq!(
            wall_clock_ratchet_skip(Some(std::ffi::OsStr::new("1"))),
            None
        );
    }

    #[test]
    fn fixture_writers_and_readers_release_handles_before_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reused.h5");
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            // Exercise the former subprocess-spawning test alongside live fixture writers.
            // This also runs under nextest, whose usual process isolation would hide #1041.
            scope.spawn(|| {
                start.wait();
                for _ in 0..32 {
                    wall_clock_ratchet_reports_skip_without_explicit_opt_in();
                }
            });
            start.wait();
            for _ in 0..32 {
                // Reusing the path also checks that neither reader retains an HDF5 object that
                // would prevent the next writer from truncating the file.
                for (write, dataset) in [
                    (write_synth_2p as fn(&std::path::Path, usize), "events_2p"),
                    (write_synth_3p, "events_3p"),
                    (|p, n| write_synth_3p_chunked(p, n, 8, 1), "events_3p"),
                ] {
                    write(&path, 17);
                    let bulk = read_compound(&path, dataset).unwrap();
                    assert_eq!(compound_columns(&path, dataset).unwrap().len(), bulk.len());
                    let mut rows = 0;
                    stream_compound(&path, dataset, 5, |slab| {
                        rows += slab[0].1.len();
                        Ok(())
                    })
                    .unwrap();
                    assert_eq!(rows, 17);
                }
            }
        });
    }

    #[test]
    fn concurrent_readers_release_handles_before_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shared.h5");
        for _ in 0..16 {
            write_synth_2p(&path, 17);
            std::thread::scope(|scope| {
                for _ in 0..2 {
                    scope.spawn(|| {
                        let bulk = read_compound(&path, "events_2p").unwrap();
                        stream_compound(&path, "events_2p", 17, |slab| {
                            assert_eq!(slab, bulk);
                            Ok(())
                        })
                        .unwrap();
                    });
                }
            });
        }
    }

    /// #325 perf ratchet: the streaming slab reader must not re-inflate each chunk once per slab.
    ///
    /// Relative wall-clock comparison: compare the streaming read of a
    /// COMPRESSED CHUNKED dataset against one bulk `read_compound` of the same file, best-of-N. Both
    /// sides decompress the same bytes exactly once if the slab is chunk-aligned, so the ratio is
    /// ~1×; with a sub-chunk slab libhdf5 re-inflates every chunk once per slab, which is the 8×
    /// (here) / 4× (measured end-to-end on a 1 M-row chunk) regression this guards.
    ///
    /// Opt-in only (`TESSERA_PERF_RATCHET=1`) on reserved CPUs. The deterministic
    /// `chunk_aligned_slab_rounds_up_to_whole_chunks` and correctness tests run everywhere.
    #[test]
    fn chunked_stream_read_does_not_reinflate_each_chunk() {
        if let Some(skip) =
            wall_clock_ratchet_skip(std::env::var_os("TESSERA_PERF_RATCHET").as_deref())
        {
            eprintln!("{skip}"); // guardrails-ok: visible skip is part of the opt-in contract.
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("ratchet_3p.h5");
        // One 1,048,576-row chunk plus a ragged tail: the default 65,536-row slab is 1/16th of a
        // chunk, so an unaligned reader inflates each chunk 16x. The gap has to be wide because
        // BOTH sides also pay the same per-row transpose, which dilutes the ratio — at 8x the
        // measured spread was only 2.07x against a 2.0 gate, too thin to be a reliable guard.
        let rows = (1 << 20) + 12_345;
        write_synth_3p_chunked(&h5, rows, 1 << 20, 6);

        let best = |run: &dyn Fn()| -> f64 {
            let mut m = f64::MAX;
            for _ in 0..3 {
                let t = std::time::Instant::now();
                run();
                m = m.min(t.elapsed().as_secs_f64());
            }
            m
        };
        let _ = read_compound(&h5, "events_3p").unwrap(); // warm the page cache for both sides
        let bulk = best(&|| {
            read_compound(&h5, "events_3p").unwrap();
        });
        let streamed = best(&|| {
            stream_compound(&h5, "events_3p", STREAM_SLAB_ROWS, |_| Ok(())).unwrap();
        });
        let ratio = streamed / bulk;
        assert!(
            ratio < 2.0,
            "streaming re-read overhead {ratio:.2}x vs one bulk read (regression — is the slab \
             still chunk-aligned? a sub-chunk slab re-inflates every chunk once per slab)"
        );
    }

    #[test]
    fn stream_compound_concatenated_matches_whole_file() {
        // The generic streaming path's slab decode == the whole-file decode when row-aligned.
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST_2p.h5");
        write_synth_2p(&h5, 5000);

        let whole = read_compound(&h5, "events_2p").unwrap();
        let mut acc: Option<TableData> = None;
        stream_compound(&h5, "events_2p", 999, |slab| {
            match acc.as_mut() {
                None => acc = Some(slab),
                Some(a) => {
                    for (i, (_, c)) in slab.into_iter().enumerate() {
                        a[i].1.extend(&c)?;
                    }
                }
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(acc.unwrap(), whole, "streamed slabs != whole-file");
    }

    #[test]
    fn ingest_3p_transposes_to_columns_and_builds_listmode() {
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST_events.h5");
        write_synth_3p(&h5, 100);

        let cols = read_events_3p(&h5, "events_3p").unwrap();
        // 1 ms + 3 id + 3 en + 3 vtx + 1 lt = 11 columns, each 100 rows
        assert_eq!(cols.len(), 11);
        assert!(cols.iter().all(|(_, c)| c.len() == 100));
        let names: Vec<&str> = cols.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names[0], "ms");
        assert!(
            names.contains(&"id_2")
                && names.contains(&"en_0")
                && names.contains(&"vtx_1")
                && names.contains(&"lt")
        );
        // ms is the monotonic event index
        let ColumnData::U32(ms) = &cols[0].1 else {
            panic!()
        };
        assert_eq!(ms[0], 0);
        assert_eq!(ms[99], 99);

        let (sealed, payloads) = to_listmode_product(
            &cols,
            "DP06-lm",
            "2024-01-01T00:00:00Z",
            "LIST0000_events.h5",
            "events",
            "ms",
            &[],
        )
        .unwrap();
        assert_eq!(sealed.product, "listmode");
        assert_eq!(sealed.metadata.get("modality"), None);
        assert_eq!(sealed.sources[0].reference, "LIST0000_events.h5");

        let out = dir.path().join("lm.tsra");
        tessera_io::pack(&sealed, &payloads, &out).unwrap();
        let mut r = tessera_io::Reader::open(&out).unwrap();
        // round-trips through Vortex: decode the events table back
        let bytes = r.read_block("events").unwrap();
        let back = table::decode(
            &tessera_core::block::table::TableSpec {
                columns: cols
                    .iter()
                    .map(|(n, c)| Column {
                        name: n.clone(),
                        dtype: c.numpy_code().into(),
                        codec: None,
                        ..Default::default()
                    })
                    .collect(),
                rows: 100,
                row_index: Some("ms".into()),
                partition: None,
                edition: None,
                codec_profile: None,
            },
            &bytes,
        )
        .unwrap();
        assert_eq!(back, cols);
    }

    #[test]
    fn ingest_2p_transposes_distinct_member_set_to_columns() {
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST_2p.h5");
        write_synth_2p(&h5, 64);

        let cols = read_events_2p(&h5, "events_2p").unwrap();
        // 1 ms + 2 en + 2 ax + 2 tx + 3 vtx = 10 columns, each 64 rows
        assert_eq!(cols.len(), 10);
        assert!(cols.iter().all(|(_, c)| c.len() == 64));
        let by: std::collections::HashMap<&str, &ColumnData> =
            cols.iter().map(|(n, c)| (n.as_str(), c)).collect();
        // the 2p member set differs from 3p: ax (u1) + tx (u2), no id/lt
        assert_eq!(by["ax_0"].numpy_code(), "u1");
        assert_eq!(by["tx_1"].numpy_code(), "u2");
        assert_eq!(by["vtx_2"].numpy_code(), "f4");
        assert!(!by.contains_key("lt") && !by.contains_key("id_0"));
        let ColumnData::U8(ax0) = by["ax_0"] else {
            panic!()
        };
        assert_eq!(ax0[63], 63);

        // round-trips through the Vortex table backend (u8 column included)
        let (sealed, payloads) = to_listmode_product(
            &cols,
            "DP06-2p",
            "2024-01-01T00:00:00Z",
            "LIST0000_events.h5",
            "events",
            "ms",
            &[],
        )
        .unwrap();
        let out = dir.path().join("lm2p.tsra");
        tessera_io::pack(&sealed, &payloads, &out).unwrap();
        let mut r = tessera_io::Reader::open(&out).unwrap();
        let bytes = r.read_block("events").unwrap();
        let spec = TableSpec {
            columns: cols
                .iter()
                .map(|(n, c)| Column {
                    name: n.clone(),
                    dtype: c.numpy_code().into(),
                    codec: None,
                    ..Default::default()
                })
                .collect(),
            rows: 64,
            row_index: Some("ms".into()),
            partition: None,
            edition: None,
            codec_profile: None,
        };
        assert_eq!(table::decode(&spec, &bytes).unwrap(), cols);
    }

    /// The `content_hash` both paths seal for these rows. ADR-0064 PR D's switch from `events_NNNN` to
    /// `events/NNNN` left it unchanged (`blake3:1d5468…5123`, read against the unswitched writers at
    /// `11280ba`). The vortex 0.93 table-byte event (ADR-0024's 2026-11-09 amendment, #635) moved it,
    /// because every table block is re-encoded.
    const WRITER_CONTENT_HASH: &str =
        "blake3:9208e00be90730986dbcf3aa89f0d5da21a4d6bfd39eb0582115d027add95c27";

    /// ADR-0064 §6's block projection: per block, in manifest order, `name`, `kind`, `digest`,
    /// `spec.rows`, `spec.row_index` and `spec.partition`.
    #[allow(clippy::type_complexity)]
    fn block_projection(
        m: &Manifest,
    ) -> Vec<(
        String,
        BlockKind,
        Option<String>,
        u64,
        Option<String>,
        Option<Partition>,
    )> {
        m.blocks
            .iter()
            .map(|b| {
                let spec: TableSpec = serde_json::from_value(b.spec.clone()).unwrap();
                (
                    b.name.to_string(),
                    b.kind,
                    b.digest.clone(),
                    spec.rows,
                    spec.row_index,
                    spec.partition,
                )
            })
            .collect()
    }

    #[test]
    fn whole_file_and_streamed_multi_block_match_at_n_blocks() {
        // The N-block extension of `streamed_2p_ingest_is_byte_identical_to_whole_file_read`: when
        // total_rows > block_rows the per-block partition is exercised on BOTH paths, and they MUST
        // agree on content_hash (= same per-block split + same per-block bytes). Test seam:
        // `block_rows = ROWS_PER_GROUP` (1 row-group/block) so the multi-block path runs without
        // having to materialise 4M+ rows. Production paths pin block_rows = BLOCK_ROWS.
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST_2p.h5");
        // Pick a row count that produces > 1 block at the test block_rows (1 row-group/block) —
        // ROWS_PER_GROUP*2 + remainder → 3 blocks at the smallest legal block_rows
        // (=ROWS_PER_GROUP, since the sink requires a multiple of ROWS_PER_GROUP).
        let rows = tessera_io::table::ROWS_PER_GROUP * 2 + 1234;
        write_synth_2p(&h5, rows);
        let block_rows = tessera_io::table::ROWS_PER_GROUP as u64;

        // streamed multi-block path (test seam: small block_rows).
        let cfg = tessera_io::WriteConfig::for_system().workers(4);
        let stream_out = dir.path().join("streamed.tsra");
        let streamed = stream_to_listmode_product_2p_to_file_with_block_rows(
            &h5,
            "events_2p",
            "DP06-2p",
            "2024-01-01T00:00:00Z",
            999, // misaligned slab — exercises slab→row-group→block re-chunking
            &dir.path().join("stage_stream"),
            &stream_out,
            &cfg,
            block_rows,
        )
        .unwrap();

        // whole-file multi-block path (test seam: matching block_rows).
        let cols = read_events_2p(&h5, "events_2p").unwrap();
        let (batch, _payloads) = to_listmode_product_partitioned(
            &cols,
            "DP06-2p",
            "2024-01-01T00:00:00Z",
            &h5.display().to_string(),
            block_rows,
            "events",
            "ms",
            &[],
            None,
        )
        .unwrap();

        // ADR-0064 §6: the two paths' description, sources and column annotations legitimately
        // differ, so they are compared on the block projection, which holds the partition (names
        // and markers) as well as the bytes.
        assert_eq!(
            block_projection(&streamed),
            block_projection(&batch),
            "whole-file ↔ streamed multi-block block projection"
        );
        let leaves: Vec<(&str, Option<Partition>)> = batch
            .blocks
            .iter()
            .map(|b| (b.name.as_str(), marker(b).unwrap()))
            .collect();
        let leaf = |index, last| Some(Partition { index, last });
        assert_eq!(
            leaves,
            [
                ("events/0000", leaf(0, false)),
                ("events/0001", leaf(1, false)),
                ("events/0002", leaf(2, true)),
            ]
        );
        for m in [&streamed, &batch] {
            check_partitions(&m.blocks).unwrap();
            assert!(matches!(
                table_group(&m.blocks, "events").unwrap(),
                TableGroup::Partitioned { .. }
            ));
        }
        // Names and markers are in no payload, so the switch from `events_NNNN` moved
        // `manifest_hash` only, and both paths seal the same `content_hash`.
        assert_eq!(
            streamed.content_hash, batch.content_hash,
            "whole-file ↔ streamed multi-block content_hash mismatch"
        );
        assert_eq!(batch.content_hash.as_deref(), Some(WRITER_CONTENT_HASH));
    }

    #[test]
    fn ingested_multi_block_listmode_is_queryable_cross_block() {
        // The goal through-line: ingest a real multi-block listmode acquisition, then read + query
        // it ACROSS its `events/NNNN` leaves via the generic `LogicalTableView` — listmode is just
        // one multi-block table the cross-block engine spans. End-to-end on the actual ingest path
        // (not the synthetic test seam the LogicalTableView unit tests use).
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST_2p.h5");
        let rows = tessera_io::table::ROWS_PER_GROUP * 2 + 1234; // > 1 block at the test block_rows
        write_synth_2p(&h5, rows);
        let block_rows = tessera_io::table::ROWS_PER_GROUP as u64;

        let out = dir.path().join("lm.tsra");
        let cfg = tessera_io::WriteConfig::for_system().workers(4);
        stream_to_listmode_product_2p_to_file_with_block_rows(
            &h5,
            "events_2p",
            "DP06-2p",
            "2024-01-01T00:00:00Z",
            999, // misaligned slab — exercises slab→row-group→block re-chunking
            &dir.path().join("stage"),
            &out,
            &cfg,
            block_rows,
        )
        .unwrap();

        // Read the sealed multi-block product back and query across its blocks.
        let mut r = tessera_io::Reader::open(&out).unwrap();
        let view = r.logical_table("events").unwrap();
        assert!(
            view.block_count() > 1,
            "expected a multi-block listmode product, got {} block(s)",
            view.block_count()
        );
        assert_eq!(
            view.row_count(),
            rows as u64,
            "logical row count = total events"
        );

        // `ms` is the global event index (write_synth_2p sets ms = k), so the concatenated logical
        // column spans every block in order and equals 0..rows.
        let ms = view
            .column(&mut r, "ms")
            .unwrap()
            .as_i64()
            .expect("ms is integer");
        assert_eq!(ms.len(), rows);
        assert_eq!(ms.first().copied(), Some(0));
        assert_eq!(ms.last().copied(), Some(rows as i64 - 1));
        assert!(
            ms.windows(2).all(|w| w[1] == w[0] + 1),
            "ms must be the dense row index across block boundaries"
        );

        // take() across block boundaries returns rows in CALLER order (ms == requested index).
        let want: [u64; 5] = [block_rows + 5, 0, block_rows * 2 + 3, block_rows - 1, 7];
        let got = view.take(&mut r, &want).unwrap();
        let got_ms = got
            .iter()
            .find(|(n, _)| n.as_str() == "ms")
            .unwrap()
            .1
            .as_i64()
            .unwrap();
        assert_eq!(got_ms, want.iter().map(|&x| x as i64).collect::<Vec<_>>());

        // prune-before-read: a range wholly inside block 1 returns ONLY that block index.
        let lo = (block_rows + 10) as i64;
        let hi = (block_rows + 20) as i64;
        assert_eq!(
            view.select_blocks_overlapping(&mut r, "ms", lo, hi)
                .unwrap(),
            vec![1],
            "a range inside one block must prune to that block alone"
        );
    }

    #[test]
    fn streamed_2p_ingest_is_byte_identical_to_whole_file_read() {
        // ADR-0026 §3: bounded-memory row-slab streaming → the SAME sealed product as the whole-file read.
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST_2p.h5");
        write_synth_2p(&h5, 5000); // > one slab below

        // streamed: a deliberately small 999-row slab (NOT aligned to the 65536 row-group grid) so
        // multiple hyperslab reads + spill + compaction all run — the bounded-memory path.
        let (streamed, _p) = stream_to_listmode_product_2p(
            &h5,
            "events_2p",
            "DP06-2p",
            "2024-01-01T00:00:00Z",
            999,
            &dir.path().join("stage"),
        )
        .unwrap();
        streamed.verify().unwrap();

        // whole-file batch path over the same data.
        let cols = read_events_2p(&h5, "events_2p").unwrap();
        let (batch, _p) = to_listmode_product(
            &cols,
            "DP06-2p",
            "2024-01-01T00:00:00Z",
            &h5.display().to_string(),
            "events",
            "ms",
            &[],
        )
        .unwrap();

        // byte-identical content: the slab size never changes the canonical row-group bytes.
        assert_eq!(streamed.content_hash, batch.content_hash);
    }

    #[test]
    fn block_prefix_renames_blocks_and_byte_identical_under_same_prefix() {
        // Step 2 lift: the generic engine must be able to drive non-default `block_prefix` (e.g.
        // `coin_3p`) + non-default `row_index` (e.g. `time_ps`). Two contracts:
        //   1. Block name(s) honor the prefix — a small acquisition stays single-block named
        //      `<prefix>`; a multi-block product produces the leaves `<prefix>/NNNN`.
        //   2. Same DATA + same `block_prefix` + same `row_index` → byte-identical content_hash
        //      (the prefix is part of the partition SSoT, not part of the encoded bytes).
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST_2p.h5");
        write_synth_2p(&h5, 64); // small → single block
        let cols = read_events_2p(&h5, "events_2p").unwrap();

        let (a, _) = to_listmode_product(
            &cols,
            "DP06-coin",
            "2024-01-01T00:00:00Z",
            &h5.display().to_string(),
            "coin_3p",
            "time_ps",
            &[],
        )
        .unwrap();
        // single-block: the block carries the prefix as its full name (no NNNN suffix).
        assert_eq!(a.blocks.len(), 1);
        assert_eq!(a.blocks[0].name, "coin_3p");

        // Determinism under the same prefix: re-running produces byte-identical seal.
        let (b, _) = to_listmode_product(
            &cols,
            "DP06-coin",
            "2024-01-01T00:00:00Z",
            &h5.display().to_string(),
            "coin_3p",
            "time_ps",
            &[],
        )
        .unwrap();
        assert_eq!(a.content_hash, b.content_hash);
        assert_eq!(a.manifest_hash, b.manifest_hash);

        // Different prefix → different block name (and thus different manifest seal); the
        // partition SSoT puts the prefix into the per-block name, not the encoded bytes.
        let (c, _) = to_listmode_product(
            &cols,
            "DP06-coin",
            "2024-01-01T00:00:00Z",
            &h5.display().to_string(),
            "singles",
            "time_ps",
            &[],
        )
        .unwrap();
        assert_eq!(c.blocks[0].name, "singles");
        assert_ne!(a.manifest_hash, c.manifest_hash);

        // Multi-block exercise: the test-seam partitioned API at a small block_rows splits the
        // same data into the leaves `<prefix>/NNNN` per the format SSoT.
        let rows = tessera_io::table::ROWS_PER_GROUP * 2 + 100;
        let big_h5 = dir.path().join("LIST_2p_big.h5");
        write_synth_2p(&big_h5, rows);
        let big_cols = read_events_2p(&big_h5, "events_2p").unwrap();
        let block_rows = tessera_io::table::ROWS_PER_GROUP as u64;
        let (multi, _) = to_listmode_product_partitioned(
            &big_cols,
            "DP06-coin",
            "2024-01-01T00:00:00Z",
            &big_h5.display().to_string(),
            block_rows,
            "coin_3p",
            "time_ps",
            &[],
            None,
        )
        .unwrap();
        assert!(
            multi.blocks.len() > 1,
            "expected multi-block partition at rows={rows}"
        );
        assert!(
            multi.blocks.iter().all(|b| b.name.starts_with("coin_3p/")),
            "all multi-block names must carry the requested prefix; got {:?}",
            multi.blocks.iter().map(|b| &b.name).collect::<Vec<_>>()
        );
    }
}
