//! `tessera` — pack / unpack / verify / inspect `.tsra` products (ROADMAP P4, #205).
//!
//! A thin shell over `tessera-core` (format/spine) + `tessera-io` (container). Every command
//! that opens a `.tsra` verifies its magic + manifest seal; `verify` additionally checks every
//! block's stored bytes against its recorded digest.

mod bench;
#[cfg(feature = "hdf5")]
mod bench_compare;
mod bench_compare_options;
mod collection;
mod exit;
mod info;
mod nav;
mod provenance;
mod repository;
mod resource;
#[cfg(feature = "sql")]
mod sql;
#[cfg(test)]
mod test_support;
mod trust;
mod version;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tessera_core::collection::{member_filename, MemberKind};
use tessera_core::SchemaRegistry;
use tessera_ingest::{column_meta as ingest_column_meta, engine, spec as ingest_spec};
use tessera_io::{pack_dir, parse_byte_size, unpack, Reader};

/// Cloud-URL prefixes the `cloud` feature recognises. Used to detect a URL-shaped argument and
/// route it through `tessera_io::open_url` instead of the local file path.
#[cfg(feature = "cloud")]
const CLOUD_SCHEMES: &[&str] = &["s3://", "http://", "https://"];

/// Returns `Some(url_str)` when `arg` looks like a cloud URL handled by `tessera_io::open_url`,
/// else `None` (caller falls back to local-path `Reader::open`).
#[cfg(feature = "cloud")]
fn cloud_url(arg: &std::path::Path) -> Option<String> {
    let s = arg.to_str()?;
    if CLOUD_SCHEMES.iter().any(|p| s.starts_with(p)) {
        Some(s.to_string())
    } else {
        None
    }
}

/// Open a `.tsra` from either a local file path or — when the `cloud` feature is enabled — an
/// `s3://` / `http(s)://` URL. Returns a boxed [`tessera_core::Manifest`] reader trampoline: the
/// callers (`inspect`/`verify`) only need the manifest + per-block reads, both of which the
/// trampoline forwards without leaking the concrete `Reader<R>` generic parameter to the CLI.
fn open_local_or_url(arg: &std::path::Path) -> tessera_core::Result<Box<dyn TsraSource>> {
    #[cfg(feature = "cloud")]
    if let Some(url) = cloud_url(arg) {
        let r = tessera_io::open_url(&url)?;
        return Ok(Box::new(r));
    }
    Ok(Box::new(Reader::open(arg)?))
}

/// CLI-only erased view over a `Reader<R>` — narrows the trait-object surface to the few
/// methods `inspect` / `verify` / `extract` actually need (manifest access, per-block read,
/// bounded-memory stream). Hides the concrete `R` (local `File` vs `ObjectStoreReader`)
/// behind a single boxed handle.
trait TsraSource {
    fn manifest(&self) -> &tessera_core::Manifest;
    /// Bounded-memory copy of a block's bytes into `w`, digest-verified after the last byte.
    /// Delegates to [`Reader::stream_block`] — preserves the same integrity contract: on
    /// `Err(Integrity)` the writer already saw the unverified bytes, so callers must stage to
    /// a temp path and only expose the final destination on `Ok`.
    fn stream_block_to(
        &mut self,
        name: &str,
        w: &mut dyn std::io::Write,
    ) -> tessera_core::Result<u64>;
    /// Verify every block payload at bounded RSS, returning a typed `BlockIntegrity` (naming
    /// `label` + the block) on the first corrupt block. Delegates to [`Reader::verify_payloads`].
    fn verify_payloads(&mut self, label: &str) -> tessera_core::Result<()>;
}

impl<R: std::io::Read + std::io::Seek> TsraSource for Reader<R> {
    fn manifest(&self) -> &tessera_core::Manifest {
        Reader::manifest(self)
    }
    fn stream_block_to(
        &mut self,
        name: &str,
        mut w: &mut dyn std::io::Write,
    ) -> tessera_core::Result<u64> {
        // `Reader::stream_block` is generic over `W: Write` (implicit `Sized`), so re-borrow the
        // trait object as `&mut &mut dyn Write` — the mutable-reference impl of `Write` is itself
        // `Sized`, which keeps the generic happy without changing the underlying writer.
        Reader::stream_block(self, name, &mut w)
    }
    fn verify_payloads(&mut self, label: &str) -> tessera_core::Result<()> {
        Reader::verify_payloads(self, label)
    }
}

/// The `inspect --resolve-config` lines for `file` — the config a product's `generation.config_ref`
/// actually points at (#452 part 1, ADR-0058 §2).
///
/// Lives here rather than in `nav` because resolving needs the [`TsraSource`] handle, while `nav`
/// stays a pure renderer over bytes someone else read. The two "nothing to resolve" cases return
/// `Ok` with a line saying so: nothing was promised, so nothing is broken. `Err` is reserved for a
/// `config_ref` that IS set and names no carried block — a sealed reference that does not hold.
fn resolved_config_lines(
    r: &mut dyn TsraSource,
    file: &std::path::Path,
    full: bool,
) -> tessera_core::Result<Vec<String>> {
    let Some(g) = r.manifest().generation.clone() else {
        return Ok(vec![
            "generation    (none — this product carries no generation record to resolve)"
                .to_string(),
        ]);
    };
    let Some(digest) = g.config_ref else {
        return Ok(vec![
            "  config      (none — this generation record has no config_ref)".to_string(),
        ]);
    };
    let label = file.display().to_string();
    // Locate from the manifest alone, then drop that borrow before reading: the Blob spec's `size` is
    // what makes the inline-or-extract decision answerable without fetching a byte of a multi-GB config.
    let cb = nav::config_block(r.manifest(), &label, &digest)?;
    let bytes = if nav::config_inlines(&cb) {
        // Buffering IS what inlining means, and `config_inlines` has already capped this at the
        // inline limit. `stream_block_to` verifies the digest after the last byte and works over a
        // cloud URL too; on `Err` the `?` drops the unverified bytes instead of rendering them.
        let mut buf = Vec::new();
        r.stream_block_to(&cb.name, &mut buf)?;
        Some(buf)
    } else {
        None
    };
    Ok(nav::config_lines(&cb, bytes.as_deref(), &label, full))
}

/// Grouped top-level help (#249) — clap 4 doesn't group subcommands natively, so we render a
/// hand-authored command reference by command family via a custom `help_template`. Per-command
/// detail (`tsra help <cmd>`) still comes from each variant's own `///` doc + positional
/// descriptions (#243), unchanged. The `every_subcommand_is_grouped_in_help` test guards drift.
const HELP_TEMPLATE: &str = "\
{about}

{usage-heading} {usage}

Inspect & navigate:
  inspect     Manifest summary (id, product, blocks, hashes; --resolve-config reads the recipe)
  verify      Verify integrity (magic, seal, every block digest)
  provenance  Walk the derived_from DAG — producer + recipe + identity per hop
  schema      Validate against the embedded product schema (--json dumps it)
  tree        Render the .tsra as a navigable hierarchy
  ls          List one node's children (meta / a block / sources)
  read        Read table data as CSV/TSV/NDJSON (cross-block)
  stats       Numeric overview of an array block (shape, dtype, value range)
  slice       Pull a plane/line/point of an array block (--index z,:,: · --format csv|json|npy|png)
  project     Collapse an array along an axis → 2-D image (--mode max|mean|sum)
  pyramid     Build a multiscale pyramid of an array block → a new .tsra
  export      Emit a FAIR discovery record (JSON to stdout)

Query (needs --features sql):
  sql         Run SQL (DataFusion) over a table block

Ingest & pack:
  ingest      Ingest a vendor file (or a declarative --spec) into a sealed .tsra
  pack        Pack an exploded dir (manifest.json + manifest.seal + blocks/) into a .tsra
  unpack      Explode a .tsra into a directory
  extract     Extract one block's raw bytes (digest-verified)

Versioning (content-addressed repo):
  init        Initialize a content-addressed repository for CoW versioning
  import      Import a sealed .tsra as the first version of its lineage
  commit      Commit a new version (reuses unchanged blocks by digest)
  log         Show a lineage's version history
  diff        Diff two versions (blocks + metadata)
  seal        Export a version to a standalone .tsra with its history
  publish     Export a history-free standalone .tsra for publication
  forget      Forget a lineage (objects reclaimed by gc)
  gc          Reclaim objects unreachable from any ref

Collections (catalog of products):
  collection  New / inspect / ls / verify catalogs; commit / log / diff repository versions
  pin         Set / rm / ls durable repository pins (compare-and-set)

Distribution (needs --features cloud):
  push        Push a sealed .tsra to an OCI registry
  pull        Pull a .tsra OCI artifact from a registry

Signing & trust:
  keygen      Generate an ed25519 keypair
  trust       Manage the trust store of public keys verify-sig accepts
  sign        Sign a sealed .tsra (embeds aux/signatures/<key_id>.sig.json; --sidecar for detached)
  verify-sig  Verify a sealed .tsra against its signature (embedded first, sidecar fallback)

Confidentiality (crypto-shred):
  reidentify  Recover a crypto-shred product's identity with a recipient private key (ADR-0047)
  shred       Permanently remove a product's identity envelope (aux/identity)

Diagnostics:
  info        What this build is (version, backends, build modes) — --json for machines
  bench       Bench the write engine on this host (throughput + peak RSS)

Exit codes:
  0 success; 1 other failure; 2 usage; 3 backend unavailable
  4 conflict (reread, rebuild, retry); 5 rule refusal (correct the request)
  6 store damaged or unsupported (repair or use a supported repository)

Run `tsra help <command>` for details, flags, and what to pass.

Options:
{options}";

#[derive(Parser)]
#[command(
    name = "tessera",
    version,
    about = "Tessera FAIR data-product CLI",
    help_template = HELP_TEMPLATE
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print a `.tsra` manifest summary (id, product, blocks, hashes).
    ///
    /// Prints a human summary of the manifest's identity, product, blocks, and hashes.
    ///
    /// With the `cloud` feature enabled, `file` also accepts `s3://<bucket>/<key>` or
    /// `http(s)://<host>/<key>` — the manifest is read via range-GET over the wire.
    ///
    /// `--json` emits the sealed manifest as a readable (pretty) object — the fields the seal
    /// covers, not a CLI-shaped view of them. The seal itself is not a field: under ADR-0066 it is
    /// `blake3` over the stored `manifest.json` bytes and lives in the `manifest.seal` member, so it
    /// is printed by the summary's `manifest_hash` line, not by `--json`. Three things to know
    /// before parsing it:
    ///
    /// * `producer` is polymorphic. It is a JSON OBJECT
    ///   (`{tool, version, git_commit?, git_repo?, dirty?}`) on anything sealed since ADR-0058, and
    ///   a bare STRING (`"tessera/0.0.0"`) on older products, which round-trip unchanged. It is
    ///   an untagged enum, so consumers must accept both; it is absent entirely on pre-stamp files.
    ///   `generation`, `study`, `schema` and the other optional fields are omitted when unset
    ///   rather than emitted as null.
    ///
    /// * It is not the stored bytes: `manifest.json` is stored as one line in its JCS form (`unzip -p
    ///   product.tsra manifest.json` gives those, and `b3sum` of them is the seal).
    ///
    /// * Its stability is the FORMAT's, tracked by the `tessera_version` field the dump itself
    ///   carries — this is the spec version, not the CLI's. Fields are only ever added within a
    ///   major version (that is how `producer`/`generation` arrived). An older reader reads a newer
    ///   product as follows (SPEC §4): fields it doesn't know still verify as part of the seal, it
    ///   warns `fields from a newer format revision are not interpreted: …`, and it refuses to
    ///   re-seal such a product (`commit`, `publish`) or to validate it against an embedded schema
    ///   rule it doesn't know, rather than drop or ignore them. Fields absent from an older product
    ///   take their defaults. A rename or a removal is a major-version break, and a reader refuses
    ///   a manifest whose major exceeds the one it understands. So pin behaviour to
    ///   `tessera_version`, not to the tessera binary's version.
    Inspect {
        /// The `.tsra` to summarise (or an `s3://` / `http(s)://` URL with the `cloud` feature).
        file: PathBuf,
        /// Print provenance references in full (a DICOM series' `ingested_from` lists every slice
        /// path); default collapses a multi-file edge to `<first> (+N more)`.
        #[arg(long)]
        full: bool,
        /// Deep-verify: also re-hash every block payload (bounded memory), not just the seal that
        /// `open` already checked. Exits nonzero and names the block on corruption. Slower — it
        /// reads all payloads; for a huge blob prefer the fast default (seal only) unless auditing.
        #[arg(long)]
        verify: bool,
        /// Dump the whole sealed manifest as JSON instead of the human summary — everything the
        /// seal covers (metadata, provenance, producer, generation), scriptable with `jq` and
        /// without reaching into the container format.
        #[arg(long)]
        json: bool,
        /// Dereference `generation.config_ref` to the config block it names, so the recipe reads end
        /// to end instead of ending at a digest. A small text config is printed inline; a large or
        /// binary one is named with the `extract` command that streams it. Errors if the digest names
        /// no carried block — plain `inspect` never does.
        #[arg(long)]
        resolve_config: bool,
    },
    /// Walk a product's `derived_from` provenance DAG — producer + recipe + identity per hop.
    ///
    /// `inspect` answers "who made THIS product". This answers the chain question (ADR-0058 §5):
    /// what identity did it inherit, from where, and what recipe made each hop?
    ///
    /// Parents are resolved **locally**: the product's own directory first, then an explicit
    /// `--collection`, then each `--search` directory. There is no registry/OCI resolver — a read
    /// verb should not reach the network, so a parent that only exists in a registry reads as
    /// unresolved until you fetch it.
    ///
    /// A gap (a parent at a different version, or one that could not be found) is RENDERED and still
    /// exits 0 — an unresolvable chain is the normal case and a gate should opt in with
    /// `--require-complete`. A cycle is a malformed DAG and always exits nonzero.
    Provenance {
        /// The `.tsra` whose provenance to walk.
        file: PathBuf,
        /// Extra directory to resolve parents from. Repeatable. Indexed by (lineage id, version), so
        /// a directory holding two commits of one parent still matches the pinned one.
        #[arg(long)]
        search: Vec<PathBuf>,
        /// A `collection.json` whose members are candidate parents.
        #[arg(long)]
        collection: Option<PathBuf>,
        /// Stop after N hops (edges at the cap are shown; their parents are not walked).
        #[arg(long)]
        depth: Option<usize>,
        /// Machine-readable walk: `{root, complete, gaps, hops: [{depth, role, outcome, …}]}`.
        #[arg(long)]
        json: bool,
        /// Print references and digests in full instead of collapsing them.
        #[arg(long)]
        full: bool,
        /// Exit nonzero unless every hop is proven (or a legitimate external leaf) — the gate mode.
        #[arg(long)]
        require_complete: bool,
    },
    /// Verify a `.tsra`'s integrity (magic, seal, every block digest).
    ///
    /// Opens + fully verifies the container (magic, manifest seal, every block digest).
    /// Exits 0 if valid.
    ///
    /// With the `cloud` feature, `file` also accepts `s3://` / `http(s)://` URLs.
    Verify {
        /// The `.tsra` to verify (or an `s3://` / `http(s)://` URL with the `cloud` feature).
        file: PathBuf,
        /// Worker threads for the parallel payload probe. Overrides `TESSERA_WORKERS` and
        /// `.tessera/config.toml`; omitted, the resource-cap resolver picks the machine default.
        /// Ignored for a URL, which verifies serially.
        #[arg(long)]
        workers: Option<usize>,
    },
    /// Render a `.tsra` as a navigable hierarchy tree.
    ///
    /// Renders the root status (product · schema · sealed · signed), `meta` fields, every block
    /// with its columns / array spec, and `sources`. A partitioned table (leaves `pairs/NNNN`) is one
    /// node `pairs/` with its columns; `--full` lists its leaves under it.
    Tree {
        /// The `.tsra` to render.
        file: PathBuf,
        /// Print provenance references in full instead of collapsing a multi-file edge, and list a
        /// partitioned table's leaves.
        #[arg(long)]
        full: bool,
        /// Deep-verify: re-hash every block payload (bounded memory) before rendering; the root
        /// badge becomes `verified✓`, or the command exits nonzero naming the corrupt block. The
        /// fast default only shows `sealed` (the seal `open` verified), not payload integrity (#268).
        #[arg(long)]
        verify: bool,
    },
    /// List one node's children (top level, `meta`, a block, or `sources`).
    ///
    /// No PATH = top level (`meta`, blocks, `sources`; a partitioned table's leaves `pairs/NNNN` are
    /// one line `pairs/`); `PATH=meta` = metadata fields; `PATH=<block>` = a table's columns or an
    /// array's spec; `PATH=<table>` = a partitioned table's columns and leaves; `PATH=sources` = edges.
    Ls {
        /// The `.tsra` to list.
        file: PathBuf,
        /// Node to list (a block or table name, `meta`, or `sources`). Omit for the top level.
        path: Option<String>,
        /// For `sources`: list every file in a multi-file edge instead of the first 8.
        #[arg(long)]
        full: bool,
    },
    /// Read table data as CSV/TSV/NDJSON over the logical cross-block view.
    ///
    /// Extracts table data over the **logical** (cross-block) view as CSV/TSV/NDJSON — a read of
    /// `pairs` spans every leaf `pairs/NNNN` of a partitioned table (and `events` every legacy
    /// `events_NNNN` block), projecting only the requested columns per block.
    Read {
        /// The `.tsra` to read.
        file: PathBuf,
        /// Table name: a block, or a multi-block table like `pairs` (leaves `pairs/NNNN`).
        block: String,
        /// Columns to project (repeatable **or** comma-list: `-c ms -c en` or `-c ms,en`). Omit for
        /// all columns in schema order.
        #[arg(long = "column", short = 'c', value_delimiter = ',')]
        column: Vec<String>,
        /// Row range `A:B` (half-open); each side optional/negative-from-end: `91500:`, `:100`,
        /// `-10:-1`, `:`. Overrides `--limit`.
        #[arg(long, allow_hyphen_values = true, conflicts_with_all = ["head", "tail", "at"])]
        rows: Option<String>,
        /// The first N rows.
        #[arg(long, conflicts_with_all = ["rows", "tail", "at"])]
        head: Option<u64>,
        /// The last N rows.
        #[arg(long, conflicts_with_all = ["rows", "head", "at"])]
        tail: Option<u64>,
        /// Exactly the one row at index I (negative = from the end, e.g. `--at -1`).
        #[arg(long, allow_hyphen_values = true, conflicts_with_all = ["rows", "head", "tail"])]
        at: Option<i64>,
        /// Emit every row (overrides `--limit`).
        #[arg(long)]
        all: bool,
        /// Max rows when no `--rows`/`--head`/`--tail`/`--at`/`--all` is given. Omitted, a **terminal**
        /// gets a 20-row preview while a pipe or redirect gets every row.
        #[arg(long)]
        limit: Option<u64>,
        /// Output format: `csv` (default) | `tsv` | `ndjson`.
        #[arg(long, default_value = "csv")]
        format: String,
    },
    /// Numeric overview of an **array** block (shape, dtype, value range, spatial referencing).
    ///
    /// Reports shape · dtype · chunks · codec · min/max/mean/std (raw, plus physical units when a
    /// rescale is present) · whether a world affine is carried.
    ///
    /// When the block carries a `{hash, stats}` chunk-index sidecar the statistics are exact monoid
    /// roll-ups and are read straight from it — **no block read, no decode**. Otherwise the array is
    /// decoded once. The output names which path ran and whether the numbers are exact.
    Stats {
        /// The `.tsra` to read.
        file: PathBuf,
        /// The array block to summarise (e.g. `volume`).
        block: String,
        /// Emit JSON, including `exact` and `method` — which path produced the numbers and whether
        /// they can be trusted as exact (#347).
        #[arg(long)]
        json: bool,
    },
    /// Pull a rectangular sub-region (2-D plane / 1-D line / point) of an **array** block.
    ///
    /// `--index` is numpy-style, C-order, per axis: `N` (one index, negative from end), `:` (whole
    /// axis), or `A:B` (half-open). Only intersecting chunks are decoded. Axial CT plane example:
    /// `tsra slice ct.tsra volume --index "445,:,:"`.
    Slice {
        /// The `.tsra` to read.
        file: PathBuf,
        /// The array block to slice (e.g. `volume`).
        block: String,
        /// Numpy-style per-axis index, e.g. `445,:,:` or `400:500,:,256`.
        #[arg(long, allow_hyphen_values = true, required_unless_present = "world")]
        index: Option<String>,
        /// World `L,P,S` mm point → nearest voxel via the stored affine (needs a 3-D array with a
        /// world_frame). E.g. `--world "12.3,-45.6,80.0"`. Mutually exclusive with `--index`.
        #[arg(long, allow_hyphen_values = true, conflicts_with = "index")]
        world: Option<String>,
        /// Apply the stored rescale (CT→HU, PET→Bq/mL) instead of raw stored samples.
        #[arg(long)]
        physical: bool,
        /// Output format. `npy` is the lossless path for analysis; `png` is a **lossy** 8-bit preview.
        #[arg(long, value_enum, default_value = "csv")]
        format: nav::GridFormat,
        /// Max rows for **text** output (csv/tsv/json). Omitted, a **terminal** gets a 20-row preview
        /// while a pipe or redirect gets every row. Not valid with `npy`/`png`, which always write the
        /// whole plane.
        #[arg(long)]
        limit: Option<u64>,
        /// Write every row (text formats; `npy`/`png` always do).
        #[arg(long)]
        all: bool,
        /// `png` only: explicit intensity window `lo,hi` mapped to black..white. Default: the plane's
        /// own min/max.
        #[arg(long, allow_hyphen_values = true)]
        window: Option<String>,
    },
    /// Collapse an **array** block along one axis into a projection image (MIP / mean / sum).
    ///
    /// A 3-D volume → a 2-D image. `--mode max` (MIP) over the z axis is the classic PET/CT overview.
    /// `--axis` is an axis name (`z`/`y`/`x`) or index. `--physical` applies the rescale.
    Project {
        /// The `.tsra` to read.
        file: PathBuf,
        /// The array block to project (e.g. `volume`).
        block: String,
        /// Axis to collapse: a name from the array's axes (`z`/`y`/`x`) or a 0-based index.
        #[arg(long)]
        axis: String,
        /// Reduction: `max` (MIP, default) | `mean` | `sum`.
        #[arg(long, default_value = "max")]
        mode: String,
        /// Apply the stored rescale (CT→HU, PET→Bq/mL) instead of raw stored samples.
        #[arg(long)]
        physical: bool,
        /// Output format. `npy` is the lossless path for analysis; `png` is a **lossy** 8-bit preview.
        #[arg(long, value_enum, default_value = "csv")]
        format: nav::GridFormat,
        /// Max rows for **text** output (csv/tsv/json). Omitted, a **terminal** gets a 20-row preview
        /// while a pipe or redirect gets every row. Not valid with `npy`/`png`, which always write the
        /// whole plane.
        #[arg(long)]
        limit: Option<u64>,
        /// Write every row (text formats; `npy`/`png` always do).
        #[arg(long)]
        all: bool,
        /// `png` only: explicit intensity window `lo,hi` mapped to black..white. Default: the plane's
        /// own min/max.
        #[arg(long, allow_hyphen_values = true)]
        window: Option<String>,
    },
    /// Build a multiscale pyramid of an array block (full-res + 2× downsampled levels) → a new `.tsra`.
    ///
    /// Emits a `recon` product with `<block>/0` (full resolution), `<block>/1`, `<block>/2`, … (each a
    /// 2× max-downsample carrying its `at_level` affine), `derived_from` the source. Coarse levels give
    /// fast overviews. The levels above 0 are derived blocks (`class: "derived"`): the product's
    /// `content_hash` is level 0's alone, whatever `--levels` is, and the seal covers every level.
    Pyramid {
        /// The source `.tsra`.
        file: PathBuf,
        /// The 3-D array block to build a pyramid of (e.g. `volume`).
        block: String,
        /// Output `.tsra` path for the pyramid product.
        out: PathBuf,
        /// Max downsample levels (default: until the coarsest axis ≤ 64).
        #[arg(long)]
        levels: Option<u32>,
    },
    /// Initialize a content-addressed repository for CoW versioning.
    ///
    /// Creates the repository layout (`objects/` + `refs/` + `log/`) used for copy-on-write
    /// versioning (ADR-0036).
    Init {
        /// Directory to initialize as a content-addressed repository.
        repo: PathBuf,
    },
    /// Import a sealed `.tsra` as the first version of its lineage.
    ///
    /// Imports a sealed `.tsra` into a repository as the first version of its lineage (its `id`).
    Import {
        /// The repository directory.
        repo: PathBuf,
        /// The sealed `.tsra` to import.
        file: PathBuf,
    },
    /// Commit a new version of a lineage (reuses unchanged blocks by digest).
    ///
    /// Commits a new version of a lineage with a metadata delta — reuses every unchanged block by
    /// digest, so the copy is proportional to the change (a metadata edit writes one new object).
    Commit {
        /// The repository directory.
        repo: PathBuf,
        /// The lineage id (printed by `import` / `log`).
        lineage: String,
        /// Metadata field to set, `key=value`
        /// (value parsed as JSON, else a bare string. Text that reads as a number but
        /// is not JSON's spelling (`+5`, `.5`, `01`, `inf`, `NaN`), or a number beyond ±(2^53−1), is
        /// refused, never stored as a string; quote it, `k='"…"'`, to keep it as text). Repeatable.
        #[arg(long = "set")]
        set: Vec<String>,
        /// Attach an already-encoded block from another `.tsra`: `[NAME=]SOURCE.tsra:BLOCK`
        /// (composition, not encoding). Repeatable.
        ///
        /// SOURCE must pass `tessera verify`. The copy lands primary (part of `content_hash`),
        /// whatever its class in SOURCE. A chunk index is never copied, whatever it is called:
        /// when SOURCE indexes BLOCK, the index `NAME.cidx` is rebuilt from the copied bytes and
        /// lands derived.
        #[arg(long = "add-block")]
        add_block: Vec<String>,
        /// Remove a block by name (manifest edit; the object stays for other versions). Repeatable.
        ///
        /// Its derived blocks go with it: its derived `.cidx`, and for pyramid level 0 (`BASE/0`)
        /// the derived levels above it and their indexes. Any other chunk index of it is never
        /// removed implicitly: remove it too, or the commit is refused (an index without its block
        /// is refused everywhere).
        #[arg(long = "remove-block")]
        remove_block: Vec<String>,
    },
    /// Show a lineage's version history (newest first).
    Log {
        /// The repository directory.
        repo: PathBuf,
        /// The lineage id (printed by `import`).
        lineage: String,
    },
    /// Diff two versions (blocks + metadata) with a lineage verdict.
    ///
    /// With one ref, diffs that version against its `supersedes` parent — "what this version
    /// changed".
    Diff {
        /// The repository directory.
        repo: PathBuf,
        /// Base version `manifest_hash` (or the target, if TARGET is omitted).
        first: String,
        /// Target version `manifest_hash` (optional).
        second: Option<String>,
    },
    /// Export a version to a standalone `.tsra` with its history (`git bundle`).
    ///
    /// The manifest is emitted as stored, supersedes + derivation edges intact — for archival
    /// where lineage travels with the data.
    Seal {
        /// The repository directory.
        repo: PathBuf,
        /// Version `manifest_hash` to export.
        version: String,
        /// Output `.tsra` path.
        out: PathBuf,
    },
    /// Export a history-free standalone `.tsra` for publication (`git archive`).
    ///
    /// Drops the supersedes chain, keeps derivation provenance + a `snapshot_of` breadcrumb —
    /// for publication / handover.
    Publish {
        /// The repository directory.
        repo: PathBuf,
        /// Version `manifest_hash` to publish.
        version: String,
        /// Output `.tsra` path.
        out: PathBuf,
        /// Drop even the single `snapshot_of` back-pointer (blind / clinical handover).
        #[arg(long)]
        anonymous: bool,
    },
    /// Forget a lineage (deletes its ref + log; objects reclaimed by `gc`).
    ///
    /// Now-unreachable objects are reclaimed by `gc` (blocks shared with other lineages stay).
    Forget {
        /// The repository directory.
        repo: PathBuf,
        /// The lineage id to forget.
        lineage: String,
    },
    /// Reclaim objects unreachable from any ref (run after `forget`).
    Gc {
        /// The repository directory.
        repo: PathBuf,
    },
    /// Push a sealed `.tsra` to an OCI registry (needs `--features cloud`).
    ///
    /// Uses the in-Rust OCI distribution client; needs the `cloud` feature built in.
    Push {
        /// The sealed `.tsra` to push.
        file: PathBuf,
        /// Registry reference: `[oci://]host[:port]/repo:tag`.
        reference: String,
        /// Use plain HTTP (self-hosted / CI registries) instead of HTTPS.
        #[arg(long)]
        plain_http: bool,
        /// Basic-auth username (password via `--password`).
        #[arg(long)]
        username: Option<String>,
        /// Basic-auth password.
        #[arg(long)]
        password: Option<String>,
    },
    /// Pull a `.tsra` OCI artifact from a registry (needs `--features cloud`).
    ///
    /// sha256-verified; needs the `cloud` feature built in.
    Pull {
        /// Registry reference: `[oci://]host[:port]/repo:tag`.
        reference: String,
        /// Output `.tsra` path.
        out: PathBuf,
        /// Use plain HTTP instead of HTTPS.
        #[arg(long)]
        plain_http: bool,
        /// Basic-auth username.
        #[arg(long)]
        username: Option<String>,
        /// Basic-auth password.
        #[arg(long)]
        password: Option<String>,
    },
    /// Extract one block's raw bytes to a file (digest-verified on read).
    ///
    /// Recovers a `blob` (preserved file) **byte-identical**, or any block's stored payload. The
    /// digest is re-checked on read.
    Extract {
        /// The `.tsra` to read.
        file: PathBuf,
        /// Block name (e.g. `data` for a blob product).
        block: String,
        /// Output path for the recovered bytes.
        out: PathBuf,
    },
    /// Explode a `.tsra` into a directory (`manifest.json` + `manifest.seal` + `blocks/<name>`).
    Unpack {
        /// The `.tsra` to explode.
        file: PathBuf,
        /// Output directory to write `manifest.json` + `manifest.seal` + `blocks/<name>`.
        outdir: PathBuf,
    },
    /// Pack an exploded directory (`manifest.json` + `manifest.seal` + `blocks/`) into a sealed
    /// `.tsra`.
    Pack {
        /// Exploded directory containing `manifest.json` + `manifest.seal` + `blocks/`.
        dir: PathBuf,
        /// Output `.tsra` path.
        out: PathBuf,
    },
    /// Validate a `.tsra`'s manifest against its declared product schema (required fields/blocks).
    Schema {
        /// The `.tsra` to validate.
        file: PathBuf,
        /// Print the embedded product schema as JSON (the file's own contract) instead of validating.
        #[arg(long)]
        json: bool,
    },
    /// Ingest a vendor file into a sealed `.tsra` (or run a declarative `--spec`).
    ///
    /// Ingests a vendor acquisition file into a sealed `.tsra` product (normalise at the door),
    /// or runs a declarative ingest spec (`--spec FILE`) into a sealed collection of `.tsra`
    /// products.
    Ingest {
        /// Path to a `.toml` ingest spec (ADR-0035). When given, the per-format subcommand is not
        /// required — the spec describes the whole multi-product acquisition + its derivation DAG.
        /// (Clap doesn't allow `conflicts_with` against a subcommand; the runtime dispatcher
        /// rejects the combination explicitly with a clear message.)
        #[arg(long)]
        spec: Option<PathBuf>,
        /// Output directory for the spec engine — one `.tsra` per member + `collection.json`.
        /// Defaults to `./ingest-out`.
        #[arg(long, requires = "spec")]
        out: Option<PathBuf>,
        /// Encode-thread pool for the streaming write engine (default: available parallelism).
        /// Runtime knob — never part of the spec (specs must be machine-portable).
        #[arg(long, requires = "spec")]
        workers: Option<usize>,
        /// RAM ceiling for the in-flight encode ring (accepts `512M` / `1G` / `8GiB`). Runtime
        /// knob — never part of the spec.
        #[arg(long, requires = "spec")]
        ram_budget: Option<String>,
        /// Warmup-measure read+per-core encode rate, then ask the `balanced` heuristic for the
        /// worker knee. Runtime knob — never part of the spec.
        #[arg(long, requires = "spec", conflicts_with = "workers")]
        auto: bool,
        /// Byte threshold above which `hdf-compound` with `streaming = "auto"` switches to the
        /// streaming path. Default: 256 MiB.
        #[arg(long, requires = "spec")]
        stream_threshold: Option<String>,
        /// Boxed so `Cmd` stays small: `IngestSrc::Table` carries a dozen CLI flags, and without the
        /// indirection the whole `Cmd` enum pays that variant's size on every arm
        /// (`clippy::large_enum_variant`). clap constructs it once per process, so the allocation is
        /// free in practice and the enum stops being 400 bytes wide.
        #[command(subcommand)]
        src: Option<Box<IngestSrc>>,
    },
    /// Emit a FAIR discovery record for a `.tsra` (prints JSON to stdout).
    Export {
        /// The `.tsra` to export.
        file: PathBuf,
        /// Record format: `ro-crate` (default) | `datacite`.
        #[arg(long, default_value = "ro-crate")]
        format: String,
    },
    /// Generate an ed25519 keypair (private seed mode 0600; public key to `OUT.pub`).
    ///
    /// Writes the private seed (mode 0600) to OUT and the public key to `OUT.pub`.
    Keygen {
        /// Output path for the private key seed (the public key is written to `OUT.pub`).
        out: PathBuf,
        /// Generate an `age` X25519 keypair for crypto-shred de-identification (ADR-0047) instead of
        /// the default ed25519 **signing** key. The secret goes to OUT, the recipient to `OUT.pub`.
        #[arg(long)]
        age: bool,
    },
    /// Manage the trust store of public keys `verify-sig` accepts.
    Trust {
        #[command(subcommand)]
        action: TrustAction,
    },
    /// Sign a sealed `.tsra` (embeds an `aux/signatures/<key_id>.sig.json` member by default).
    ///
    /// ed25519 over the signature envelope; the result rides **inside** the container as a
    /// non-sealed aux member (ADR-0042), so a `.tsra` shared by itself never loses its signature.
    /// Pass `--sidecar` to write the legacy detached `<file>.tsra.sig.json` instead.
    Sign {
        /// The sealed `.tsra` to sign.
        file: PathBuf,
        /// Hex-encoded 32-byte ed25519 signing-key (seed) file (from `tessera keygen`).
        #[arg(long)]
        key: PathBuf,
        /// Optional signer identity recorded in the signature (e.g. an ORCID iD URL).
        #[arg(long)]
        signer: Option<String>,
        /// Write the legacy detached `<file>.tsra.sig.json` sidecar instead of embedding the
        /// signature. Kept for the OCI double-layer distribution path (ADR-0037 §0 bug #2).
        #[arg(long)]
        sidecar: bool,
    },
    /// Verify a sealed `.tsra` against its signature (embedded first, `<file>.tsra.sig.json` fallback).
    ///
    /// Defaults to the **trust store** (the signature's `key_id` must be a key you trust);
    /// `--pubkey` checks against an explicit key. The trust stores consulted are every
    /// `--trust-dir` (or, without one, every `TESSERA_TRUST_DIR` entry — absolute paths only), then
    /// the user store
    /// (`$XDG_CONFIG_HOME/tessera/trust` or `~/.config/tessera/trust`). A repo store such as
    /// `./.tessera/trust` is never consulted unless named. On success, stderr names the accepting
    /// `key_id` and the store (or `--pubkey`) it came from. Automated verifiers should pin
    /// `--pubkey` together with `--require-signer`.
    VerifySig {
        /// The sealed `.tsra` to verify.
        file: PathBuf,
        /// Explicit hex ed25519 public-key file (skips the trust store).
        #[arg(long)]
        pubkey: Option<PathBuf>,
        /// A trust store directory to consult before the user store (repeatable; may be relative).
        /// Replaces `TESSERA_TRUST_DIR` (a `:`-separated list of absolute paths, `;` on Windows)
        /// when given.
        #[arg(long = "trust-dir", value_name = "DIR", conflicts_with = "pubkey")]
        trust_dir: Vec<PathBuf>,
        /// Also require the signature's `signer` to equal this identity (e.g. an ORCID iD URL).
        #[arg(long)]
        require_signer: Option<String>,
    },
    /// Recover a crypto-shred product's identity with a recipient private key (ADR-0047).
    ///
    /// Decrypts the `aux/identity/identity.age` envelope carried inside a `--crypto-shred` product
    /// and prints the recovered identity document (full DICOM header + curated identifying fields).
    /// The sealed product itself is de-identified; this is the "un-SOP" that a key holder can do.
    Reidentify {
        /// The crypto-shred `.tsra` to re-identify.
        file: PathBuf,
        /// Recipient `age` identity (private key) file — the `AGE-SECRET-KEY-1…` produced alongside
        /// the recipient public key given to `ingest --recipient`.
        #[arg(long)]
        identity: PathBuf,
        /// Write the recovered identity JSON here instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Crypto-shred: permanently remove a product's identity envelope (ADR-0047).
    ///
    /// Drops `aux/identity/` from the `.tsra` in place. The seal is untouched (the envelope rides
    /// outside it), so the file still verifies — the identifying material is simply gone from this
    /// copy. Combined with destroying the recipient private key, it is gone everywhere.
    Shred {
        /// The `.tsra` whose identity envelope to remove.
        file: PathBuf,
    },
    /// Run SQL (DataFusion) over a `.tsra` table block (needs `--features sql`).
    ///
    /// Registers the block's [`LogicalTableView`] as an Arrow `MemTable` under the block name
    /// (so `FROM pairs` transparently spans every leaf `pairs/NNNN`) and hands the query to
    /// DataFusion. Result is CSV (default) / TSV.
    ///
    /// Spike phase (#251): the whole block is materialized in RAM before the query runs —
    /// streaming + predicate/projection pushdown is #251 phase 2/3. `tessera sql` still parses
    /// without the feature and returns a clear "rebuild with --features sql" error.
    Sql {
        /// The `.tsra` to query.
        file: PathBuf,
        /// Table name (a block, or a multi-block table like `pairs`) to expose as the SQL table.
        block: String,
        /// The SQL query (`FROM <block>`; SELECT/WHERE/ORDER BY/LIMIT are the phase-1 target).
        query: String,
        /// Output format: `csv` (default) | `tsv`. `ndjson` is a follow-up.
        #[arg(long, default_value = "csv")]
        format: String,
    },
    /// Build and inspect catalogs; commit, log and diff collection versions (ADR-0067).
    ///
    /// The consumer verbs over the catalog the declarative ingest engine writes: `inspect` (header +
    /// seal + members), `ls` (human name + product per member), `verify` (collection seal + every
    /// member present, intact, and the pinned version).
    Collection {
        #[command(subcommand)]
        action: CollectionAction,
    },
    /// Manage durable repository GC roots with compare-and-set (ADR-0067).
    Pin {
        #[command(subcommand)]
        action: PinAction,
    },
    /// What this build is: version, compiled-in backends, build modes (ADR-0057 §7).
    ///
    /// Feature selection decides which formats are **readable**; it never changes the **bytes**
    /// produced for a readable one. This is how someone who did not build the binary can see which
    /// side of that line a failure is on. `--json` emits the same facts in a shape suitable for
    /// embedding in `aux/provenance.json`.
    Info {
        /// Emit JSON instead of the human summary.
        #[arg(long)]
        json: bool,
    },
    /// Bench the write engine on this host (throughput + peak RSS).
    ///
    /// Drives the real `StreamWriter`/`TableStreamWriter` and reports throughput + peak RSS so an
    /// operator can size RAM/threads for their acquisition rate.
    Bench {
        #[command(subcommand)]
        action: BenchAction,
    },
}

#[derive(Subcommand)]
enum CollectionAction {
    /// Commit a sealed collection, atomically supplying any new members (ADR-0067).
    /// Exit 4: moved ref; 5: rule refusal; 6: damaged or unsupported store. Other failures: 1.
    Commit {
        /// Repository directory.
        repo: PathBuf,
        /// Sealed collection.json; its id names the lineage.
        file: PathBuf,
        /// Observed tip seal. Omit only to create an absent lineage; never inferred.
        #[arg(long)]
        expected: Option<String>,
        /// New product .tsra supplied in the same locked call; repeatable.
        #[arg(long = "member")]
        members: Vec<PathBuf>,
        /// New sealed sub-collection.json supplied in the same call; repeatable.
        #[arg(long = "subcollection")]
        collections: Vec<PathBuf>,
    },
    /// Show a collection lineage log oldest first, or ancestry from a version.
    Log {
        /// Repository directory.
        repo: PathBuf,
        /// Collection lineage id, or version seal with --history.
        reference: String,
        /// Walk distinct versions in depth-first preorder: supersedes before forked_from.
        #[arg(long)]
        history: bool,
    },
    /// Diff immediate members of two stored collection versions, including order changes.
    Diff {
        /// Repository directory.
        repo: PathBuf,
        /// Old collection seal.
        old: String,
        /// New collection seal.
        new: String,
    },
    /// Assemble a collection.json from pre-sealed .tsra products (decouples membership from ingest).
    New {
        /// A pre-sealed `.tsra` product member (repeatable).
        #[arg(long = "member", required = true)]
        members: Vec<PathBuf>,
        /// Output directory: writes `collection.json` + each member as `<file_name(id)>.tsra`.
        /// Member stems are encoded by [`tessera_core::names::file_name`].
        #[arg(short, long)]
        out: PathBuf,
        /// Collection name.
        #[arg(long)]
        name: String,
        /// Collection description.
        #[arg(long, default_value = "")]
        description: String,
        /// Level schema: `collection` (generic) · `dataset` (products) · `project` · a domain level.
        #[arg(long, default_value = "collection")]
        schema: String,
        /// Optional study/grouping id.
        #[arg(long)]
        study: Option<String>,
        /// RFC-3339 identity timestamp (default: the latest member's timestamp).
        #[arg(long)]
        timestamp: Option<String>,
        /// Member role applied to all members: `raw` | `derived`.
        #[arg(long, default_value = "derived")]
        role: String,
    },
    /// Catalog header: identity, seal badge, and each member's role + reference + pinned hash.
    Inspect {
        /// The `collection.json` descriptor.
        file: PathBuf,
    },
    /// One line per member — its human `name` + product (resolved by opening each member `.tsra`).
    Ls {
        /// The `collection.json` descriptor.
        file: PathBuf,
        /// Print full pinned `manifest_hash`es and in-collection `derived_from` edges.
        #[arg(long)]
        full: bool,
    },
    /// Verify the collection seal, then that every member is present, intact, and the pinned version.
    Verify {
        /// The `collection.json` descriptor.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum PinAction {
    /// Set a pin to a stored version. Omitted --expected requires an absent pin.
    Set {
        repo: PathBuf,
        name: String,
        /// Stored version seal.
        address: String,
        /// Declared target kind, verified against the object.
        #[arg(long, value_enum)]
        kind: repository::Kind,
        /// Previously observed pin seal; never inferred.
        #[arg(long)]
        expected: Option<String>,
    },
    /// Remove a pin by CAS; objects remain until GC finds them unreachable.
    Rm {
        repo: PathBuf,
        name: String,
        /// Observed pin seal. Omission only matches an absent pin.
        #[arg(long)]
        expected: Option<String>,
    },
    /// List verified pins in name order: JSON-quoted name, kind, full seal.
    Ls { repo: PathBuf },
}

#[derive(Subcommand)]
enum BenchAction {
    /// Bench the streaming write engine (events/s + MB/s + peak RAM).
    ///
    /// Drives synthetic data or a real `.h5` through the streaming write engine.
    Write {
        /// Schema to drive: `listmode` (single-thread encode) or `blocks` (parallelizes).
        #[arg(long, default_value = "listmode")]
        schema: String,
        /// Synthetic event/block count (ignored when --input is given). ~1M is the throughput.rs default.
        #[arg(long, default_value_t = 1_048_576)]
        rows: usize,
        /// RAM ceiling for the in-flight encode ring (accepts `512M` / `1G` / `8GiB`). Defaults to 1 GiB.
        #[arg(long)]
        ram_budget: Option<String>,
        /// Encode-thread pool (single run). Mutually advisory with `--sweep`/`--auto`; without
        /// any of them, defaults to the thread budget.
        #[arg(long, conflicts_with_all = ["sweep", "auto"])]
        workers: Option<usize>,
        /// Sweep workers 1,2,4,8,… up to the thread budget and print a table — the
        /// "size your system" mode.
        #[arg(long, conflicts_with_all = ["workers", "auto"])]
        sweep: bool,
        /// Warmup-measure read+transpose vs per-core encode rate, ask the `balanced` heuristic
        /// (ADR-0034) for the worker knee, then run ONCE at that recommendation. The
        /// "adaptive thread allocator" mode — picks the knee, not max-cores.
        #[arg(long, conflicts_with_all = ["workers", "sweep"])]
        auto: bool,
        /// Real listmode `.h5` to ingest (overrides synthetic data). Drives the production
        /// `stream_to_listmode_product_2p` path.
        #[arg(long)]
        input: Option<PathBuf>,
        /// HDF5 dataset name to read from `--input` (default: `events_2p`).
        #[arg(long, default_value = "events_2p")]
        dataset: String,
        /// Seed for the MC sampler (deterministic synthetic data).
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// Head-to-head size + latency against HDF5 and Parquet on the same logical data (#388).
    ///
    /// Writes one synthetic volume and TWO synthetic tables to `.tsra`, HDF5 and Parquet — each
    /// format at its sensible DEFAULT and at a TUNED setting, all printed — then measures on-disk
    /// size, write+seal, full read, projected/column read, ROI read and integrity cost. Reports the
    /// median of N runs with spread; correctness is asserted before any timing counts. Rows where
    /// Tessera loses are included on purpose.
    ///
    /// Both table fixtures are always reported: a PERIODIC one that is adversarial for
    /// value-distribution codecs, and a CONTINUOUS one shaped after real listmode. Showing only one
    /// of them would be choosing the answer (#493).
    Compare {
        /// Which dataset(s) to run: `volume`, `table`, or `both`.
        #[arg(long, default_value = "both")]
        dataset: String,
        /// Timed runs per cell; the report prints the median and the [min..max] spread.
        #[arg(long, default_value_t = 7)]
        iters: usize,
        /// `table` for the human report, `json` for CI.
        #[arg(long, default_value = "table")]
        format: String,
        /// Also measure cold-cache reads, evicting each file with `posix_fadvise(DONTNEED)` first.
        /// Best-effort: the kernel may keep pages, so the report says so and names the kernel.
        /// Linux only: other OSes (macOS included) have no `posix_fadvise`, so `--cold` fails
        /// there with an error instead of timing warm reads under a "cold" label.
        #[arg(long)]
        cold: bool,
        /// Volume edge (N^3 int16). Default 256 = 32 MiB raw, matching the #143 harness.
        #[arg(long, default_value_t = bench_compare_options::VOL_N)]
        vol_n: usize,
        /// Table row count (`u8 + 2xf4`) for each synthetic fixture.
        #[arg(long, default_value_t = bench_compare_options::TABLE_ROWS)]
        rows: usize,
    },
}

#[derive(Subcommand)]
enum TrustAction {
    /// Trust a public key under a handle.
    ///
    /// Stores it in the user store, or `--repo` for `./.tessera/trust/` — which `verify-sig`
    /// consults only when passed with `--trust-dir` (or by absolute path in `TESSERA_TRUST_DIR`).
    Add {
        /// Hex ed25519 public-key file (e.g. `key.pub` from `tessera keygen`).
        pubkey: PathBuf,
        /// A handle for this key.
        #[arg(long)]
        name: String,
        /// The signer identity to record alongside it (e.g. an ORCID iD URL).
        #[arg(long)]
        signer: Option<String>,
        /// Store in the repo-local `./.tessera/trust/` instead of the user store.
        #[arg(long)]
        repo: bool,
    },
    /// List trusted keys, per store.
    ///
    /// Without `--repo`: the stores `verify-sig` would consult with the same `--trust-dir`
    /// flags and environment, in lookup order.
    List {
        /// List the repo-local `./.tessera/trust/` instead.
        #[arg(long, conflicts_with = "trust_dir")]
        repo: bool,
        /// A trust store directory to include, as for `verify-sig --trust-dir` (repeatable).
        #[arg(long = "trust-dir", value_name = "DIR")]
        trust_dir: Vec<PathBuf>,
    },
    /// Remove a trusted key by handle or `key_id` from the user store (or `--repo`).
    Remove {
        /// Handle or `key_id` of the key to remove.
        target: String,
        /// Remove from the repo-local `./.tessera/trust/` instead of the user store.
        #[arg(long)]
        repo: bool,
    },
}

#[derive(Subcommand)]
enum IngestSrc {
    /// DICOM image → `recon` product (lossless int16 + provenance).
    ///
    /// Encodes a DICOM image/series to a `recon` product with lossless int16 + rescale/units/
    /// modality + provenance.
    Dicom {
        /// Source `.dcm` file.
        input: PathBuf,
        /// Output `.tsra`.
        out: PathBuf,
        /// Product name (the human handle in the manifest).
        #[arg(long)]
        name: String,
        /// Acquisition timestamp (ISO-8601), recorded verbatim in the manifest.
        #[arg(long)]
        timestamp: String,
        /// Apply PS3.15 de-identification (drop PHI tags) before encoding.
        #[arg(long)]
        deidentify: bool,
        /// Crypto-shred de-identification (ADR-0047): de-identify AND encrypt the stripped identity to
        /// this `age` recipient public key (`age1…`), carried as an `aux/identity` envelope inside the
        /// `.tsra`. Repeatable for multiple recipients. `tessera reidentify` recovers it with the
        /// matching private key; `tessera shred` (or destroying the key) makes it irrecoverable.
        #[arg(long = "recipient", value_name = "AGE_PUBKEY")]
        recipient: Vec<String>,
        /// Clean label for the `ingested_from` provenance edge — replaces the input PATH in the
        /// sealed manifest (ADR-0040 PHI hygiene: an absolute path on clinical data is itself PHI).
        #[arg(long, value_name = "LABEL")]
        source_label: Option<String>,
        /// Attach metadata `key=value`
        /// (value parsed as JSON, else a bare string. Text that reads as a number but
        /// is not JSON's spelling (`+5`, `.5`, `01`, `inf`, `NaN`), or a number beyond ±(2^53−1), is
        /// refused, never stored as a string; quote it, `k='"…"'`, to keep it as text) — supplies/overrides schema
        /// fields. Repeatable: `--meta study=DUPLET-07 --meta modality=PT`.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        meta: Vec<String>,
    },
    /// DICOM series (multi-file slice stack) → 3-D `recon` product.
    ///
    /// Stacks a multi-file CT/PET slice series into one 3-D `recon` product.
    DicomSeries {
        /// The `.dcm` slice files of the series (uniform shape/modality/rescale; else rejected).
        inputs: Vec<PathBuf>,
        /// Output `.tsra`.
        #[arg(long)]
        out: PathBuf,
        /// Product name (the human handle in the manifest).
        #[arg(long)]
        name: String,
        /// Acquisition timestamp (ISO-8601).
        #[arg(long)]
        timestamp: String,
        /// Apply PS3.15 de-identification per-slice (strip PHI tags from each `.dcm` in memory before
        /// the volume is stacked; source files are NOT mutated).
        #[arg(long)]
        deidentify: bool,
        /// Crypto-shred de-identification (ADR-0047): de-identify AND encrypt the stripped identity to
        /// this `age` recipient public key, carried as an `aux/identity` envelope. Repeatable. See
        /// `tessera reidentify` / `tessera shred`.
        #[arg(long = "recipient", value_name = "AGE_PUBKEY")]
        recipient: Vec<String>,
        /// Clean label for the `ingested_from` provenance edge — replaces the per-slice joined paths
        /// (an N-slice series would embed N PHI-bearing absolute paths). ADR-0040.
        #[arg(long, value_name = "LABEL")]
        source_label: Option<String>,
        /// Attach metadata `key=value`
        /// (value parsed as JSON, else a bare string. Text that reads as a number but
        /// is not JSON's spelling (`+5`, `.5`, `01`, `inf`, `NaN`), or a number beyond ±(2^53−1), is
        /// refused, never stored as a string; quote it, `k='"…"'`, to keep it as text). Repeatable.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        meta: Vec<String>,
        /// Per-slice-rescale handling (#300): `bit-exact` (default) rejects a series whose slices
        /// carry different RescaleSlopes; `global-int16` requantizes them to one int16 scale
        /// (GE quantitative PET) + records the original per-slice slopes in metadata.
        #[arg(long, default_value = "bit-exact", value_parser = ["bit-exact", "global-int16"])]
        rescale_mode: String,
    },
    /// GE listmode HDF5 → `listmode` product (compound → columnar).
    ///
    /// Transposes compound events into columnar form (the #193 transpose).
    GeHdf5 {
        /// Source `.h5` file.
        input: PathBuf,
        /// Output `.tsra`.
        out: PathBuf,
        /// Product name.
        #[arg(long)]
        name: String,
        /// Acquisition timestamp (ISO-8601).
        #[arg(long)]
        timestamp: String,
        /// Compound dataset to read: `events_3p` (default) or `events_2p`.
        #[arg(long, default_value = "events_3p")]
        dataset: String,
        /// Clean label for the `ingested_from` provenance edge — replaces the input PATH in the
        /// sealed manifest (ADR-0040 PHI hygiene).
        #[arg(long, value_name = "LABEL")]
        source_label: Option<String>,
        /// Attach metadata `key=value`
        /// (value parsed as JSON, else a bare string. Text that reads as a number but
        /// is not JSON's spelling (`+5`, `.5`, `01`, `inf`, `NaN`), or a number beyond ±(2^53−1), is
        /// refused, never stored as a string; quote it, `k='"…"'`, to keep it as text). Repeatable.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        meta: Vec<String>,
        /// Opt-in GEDDF transform (#310): annotate columns (unit/description) + requantize the
        /// reconstructed float columns (`en`/`vtx`/`lt`) to int16 at the physical resolution
        /// (physical = raw × scale) — ~2× smaller, physically lossless. Default off → byte-identical.
        #[arg(long)]
        quantize: bool,
    },
    /// Any table-shaped file (Parquet · Arrow/Feather · CSV) → a flat `table` product.
    ///
    /// Normalises the source's *logical values* into Tessera's flat columns and re-encodes them under
    /// Tessera's own deterministic codecs (ADR-0056). The source's compression, page layout and
    /// dictionary ordering are all dropped by design: a snappy Parquet and a zstd Parquet of the same
    /// logical table produce the same `content_hash`.
    ///
    /// The verb names the **primitive**, not the format — so `ingest table` is also how you override a
    /// source that misrepresents its shape (ADR-0056 §1/§4). `--from` is sniffed from magic bytes when
    /// unambiguous; CSV has none, so it must be named.
    Table {
        /// Source file: Parquet, Arrow IPC / Feather, or CSV/TSV.
        input: PathBuf,
        /// Output `.tsra`.
        out: PathBuf,
        /// Product name (the human handle in the manifest, and an identity input).
        #[arg(long)]
        name: String,
        /// Acquisition timestamp (ISO-8601), recorded verbatim. Never defaulted from the clock — an
        /// identity input must be reproducible.
        #[arg(long)]
        timestamp: String,
        /// Source format. Sniffed from magic bytes (PAR1 / ARROW1) when omitted; required for CSV,
        /// which has none.
        #[arg(long, value_parser = ["parquet", "arrow", "csv"])]
        from: Option<String>,
        /// Drop a source column before mapping. Repeatable. The escape hatch every rejected-column
        /// error names (opaque bytes, lists, over-wide decimals).
        #[arg(long = "exclude", value_name = "COLUMN")]
        exclude: Vec<String>,
        /// CSV only: declare a column as `NAME:DTYPE`, in file order. Repeatable and **required** for
        /// CSV — Tessera infers no dtypes, because an inferred schema depends on which rows were
        /// sampled and the seal must be reproducible. Append `?` to allow NULLs (`age:i4?`).
        /// Accepted dtypes: i1 i2 i4 i8 · u1 u2 u4 u8 · f4 f8 · b1 · str.
        #[arg(long = "column", value_name = "NAME:DTYPE")]
        column: Vec<String>,
        /// CSV only: field delimiter (default `,`; pass a tab for TSV). Never sniffed.
        #[arg(long, value_name = "CHAR")]
        delimiter: Option<String>,
        /// CSV only: the file has no header row. By default row 1 is treated as a header and
        /// **cross-checked** against `--column` order, which is what catches a positional mismatch
        /// before every value lands in the wrong column.
        #[arg(long)]
        no_header: bool,
        /// CSV only: an extra field text to read as NULL (the empty field always is). Repeatable.
        #[arg(long = "null-token", value_name = "TOKEN")]
        null_token: Vec<String>,
        /// Per-column semantics TOML — `short_name` / `description` / `unit` / `scale` /
        /// `sensitivity` per column, landing INSIDE the seal (ADR-0056 §7). This is the door that
        /// keeps a generically-ingested table from being "a Parquet file with a seal on it"; the other
        /// door is `tessera commit --set …` after the fact.
        #[arg(long, value_name = "FILE")]
        column_meta: Option<PathBuf>,
        /// Clean label for the `ingested_from` provenance edge — replaces the input PATH in the
        /// sealed manifest (ADR-0040 PHI hygiene).
        #[arg(long, value_name = "LABEL")]
        source_label: Option<String>,
        /// Attach metadata `key=value`
        /// (value parsed as JSON, else a bare string. Text that reads as a number but
        /// is not JSON's spelling (`+5`, `.5`, `01`, `inf`, `NaN`), or a number beyond ±(2^53−1), is
        /// refused, never stored as a string; quote it, `k='"…"'`, to keep it as text). Repeatable.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        meta: Vec<String>,
    },
    /// Any dense numeric grid (NumPy `.npy`, or `.npz` → a collection) → an `array` product.
    ///
    /// The array twin of `ingest table`: the verb names the **primitive**, so this is also how you
    /// override a source that misrepresents its shape (ADR-0056 §1/§4). `--from` is sniffed from magic
    /// bytes (`\x93NUMPY` for `.npy`, `PK` for `.npz`), and the extension is never consulted.
    ///
    /// One wrinkle worth knowing, because it is the format's and not ours: a NumPy **structured**
    /// (record) dtype is rows of typed fields, so it seals a `table` product rather than an `array`.
    /// The shape of the data decides the primitive, and the tool does not make you predict your own
    /// dtype.
    Array {
        /// Source file: NumPy `.npy`, or `.npz` (a zip of `.npy` members).
        input: PathBuf,
        /// Output. A `.tsra` for a single array; a **directory** for a `.npz`, which is a collection
        /// (one array product per member — ADR-0056 §11).
        out: PathBuf,
        /// Product name. For a `.npz` this names the collection; each member's product is named after
        /// the archive member (`np.savez(f, energy=…)` → `energy`).
        #[arg(long)]
        name: String,
        /// Acquisition timestamp (ISO-8601). Never defaulted from the clock — an identity input must be
        /// reproducible.
        #[arg(long)]
        timestamp: String,
        /// Source format. Sniffed from magic bytes when omitted.
        #[arg(long, value_parser = ["npy", "npz"])]
        from: Option<String>,
        /// Clean label for the `ingested_from` provenance edge — replaces the input PATH in the sealed
        /// manifest (ADR-0040 PHI hygiene).
        #[arg(long, value_name = "LABEL")]
        source_label: Option<String>,
        /// Attach metadata `key=value`
        /// (value parsed as JSON, else a bare string. Text that reads as a number but
        /// is not JSON's spelling (`+5`, `.5`, `01`, `inf`, `NaN`), or a number beyond ±(2^53−1), is
        /// refused, never stored as a string; quote it, `k='"…"'`, to keep it as text). Repeatable.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        meta: Vec<String>,
    },
    /// Preserve an un-parsed file as an opaque `blob` product (the "junk" tier).
    ///
    /// Preserves an un-parsed file **bit-faithfully** as an opaque `blob` (`.l64`, `.7z`, PDF;
    /// bytes stored verbatim, blake3-sealed). Aka `junk`, for when the vendor file has earned the
    /// name.
    #[command(alias = "junk")]
    Blob {
        /// Source file (anything — the engine does not parse it).
        input: PathBuf,
        /// Output `.tsra`.
        out: PathBuf,
        /// Product name.
        #[arg(long)]
        name: String,
        /// Acquisition timestamp (ISO-8601).
        #[arg(long)]
        timestamp: String,
        /// IANA media type, if known (e.g. `application/pdf`). Defaults to opaque octet-stream.
        #[arg(long)]
        media_type: Option<String>,
        /// Clean label for the `ingested_from` provenance edge — replaces the input PATH in the
        /// sealed manifest (ADR-0040 PHI hygiene; vendor `.l64` filenames often carry patient ids).
        #[arg(long, value_name = "LABEL")]
        source_label: Option<String>,
        /// Attach metadata `key=value`
        /// (value parsed as JSON, else a bare string. Text that reads as a number but
        /// is not JSON's spelling (`+5`, `.5`, `01`, `inf`, `NaN`), or a number beyond ±(2^53−1), is
        /// refused, never stored as a string; quote it, `k='"…"'`, to keep it as text) — e.g. `--meta study=DUPLET-07`
        /// to satisfy the blob schema's recommended `study`. Repeatable.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        meta: Vec<String>,
    },
}

/// Build the grid options for `slice`/`project` from the parsed flags, refusing binary output to a
/// terminal.
///
/// A `.npy`/`.png` written to a TTY is a screenful of garbage, which is the same class of foot-gun as a
/// flag that silently does nothing — so it is an error naming the fix, rather than a surprise. Pipes and
/// redirections are not terminals, so the useful cases are unaffected (#387).
fn grid_opts(
    format: nav::GridFormat,
    limit: Option<u64>,
    all: bool,
    window: Option<&str>,
) -> tessera_core::Result<nav::GridOpts> {
    if !format.is_text() && stdout_is_terminal() {
        return Err(tessera_core::Error::Invalid(format!(
            "--format {format:?} writes binary data — redirect it to a file \
             (e.g. `> plane.{}`) or pipe it onward",
            format!("{format:?}").to_lowercase()
        )));
    }
    let window = match window {
        None => None,
        Some(w) => {
            let (lo, hi) = w.split_once(',').ok_or_else(|| {
                tessera_core::Error::Invalid(
                    "--window expects `lo,hi` (e.g. `--window -1000,2000`)".into(),
                )
            })?;
            let parse = |s: &str, which: &str| {
                s.trim().parse::<f64>().map_err(|_| {
                    tessera_core::Error::Invalid(format!("--window {which} '{s}' is not a number"))
                })
            };
            let (lo, hi) = (parse(lo, "lo")?, parse(hi, "hi")?);
            // Written as positive comparisons, not `!(lo < hi)`: a negated partial-order compare reads
            // badly AND silently accepts NaN, which `is_finite` has to rule out explicitly.
            if !lo.is_finite() || !hi.is_finite() || lo >= hi {
                return Err(tessera_core::Error::Invalid(format!(
                    "--window needs finite lo < hi (got lo {lo}, hi {hi})"
                )));
            }
            Some((lo, hi))
        }
    };
    Ok(nav::GridOpts {
        format,
        limit,
        all,
        interactive: stdout_is_terminal(),
        window,
    })
}

/// Name the manifest fields this build verified but does not interpret (ADR-0060 §2.2, RFC §13:
/// an older reader warns and reads what it can).
fn warn_newer_fields(m: &tessera_core::Manifest) {
    warn_not_interpreted("fields", m.newer_fields());
}

/// The one stderr warning for keys from a newer format revision (#573, #873): `what` names them
/// (`fields`, `collection 'x': fields`, `embedded schema rules`). Silent when `newer` is empty.
pub(crate) fn warn_not_interpreted(what: &str, newer: &[String]) {
    if !newer.is_empty() {
        eprintln!(
            "warning: {what} from a newer format revision are not interpreted: {}",
            newer.join(", ")
        );
    }
}

/// Is stdout a terminal? The one place that asks, so the default-cap rule and the refuse-binary-to-a-TTY
/// rule cannot disagree about what "interactive" means.
fn stdout_is_terminal() -> bool {
    use std::io::IsTerminal;
    std::io::stdout().is_terminal()
}

/// Print a grid write's advisories to stderr — the row-cap note (same wording as `read`'s) and the
/// `png` lossy-preview line. stdout stays pure data so `| head` and `> file` keep working.
fn grid_notes(res: &nav::GridResult) {
    if res.truncated {
        eprintln!(
            "note: showed {} of {} rows — pass --all or --limit N for more",
            res.shown, res.total
        );
    }
    if let Some(n) = &res.note {
        eprintln!("note: {n}");
    }
}

fn main() -> ExitCode {
    // Restore the default SIGPIPE disposition so piping tessera's output into `head`, `less`, etc.
    // terminates it quietly — like every standard Unix tool — instead of erroring. Rust's runtime
    // sets SIGPIPE to SIG_IGN, which turns a reader closing the pipe into a `Broken pipe` write error
    // on the streaming subcommands (`read`/`slice`/`project`) rather than a clean exit.
    #[cfg(unix)]
    // SAFETY: run once at startup before any thread is spawned; resetting a signal disposition to the
    // OS default is sound.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    // Surface library WARNs (e.g. the ingest engine's recommended-field nudge) on stderr. Quiet
    // (warn+ only), compact + timestamp-free so it reads as CLI output rather than a log.
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .without_time()
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
    let mut target = None;
    match run_with_target(Cli::parse().cmd, &mut target) {
        Ok(()) => ExitCode::SUCCESS,
        // Backend help adds compiled/disabled lists; classification still uses the single map.
        Err(e @ tessera_core::Error::BackendNotCompiled(_)) => {
            eprintln!("error: {e}.\n");
            eprint!("{}", tessera_ingest::backends::missing_backend_help());
            ExitCode::from(exit::code(&e))
        }
        Err(e) => {
            eprintln!("error: {}", exit::message(&e, target.as_ref()));
            ExitCode::from(exit::code(&e))
        }
    }
}

#[cfg(test)]
fn run(cmd: Cmd) -> tessera_core::Result<()> {
    run_with_target(cmd, &mut None)
}

fn run_with_target(cmd: Cmd, target: &mut Option<exit::Target>) -> tessera_core::Result<()> {
    *target = exit::target(&cmd);
    match cmd {
        Cmd::Inspect {
            file,
            full,
            verify,
            json,
            resolve_config,
        } => {
            // `--json` promises *exactly* the serialized manifest (#417/#479 pinned that), and a
            // resolved config is not in the manifest. Refuse the pair rather than silently dropping
            // one flag or quietly widening the documented JSON shape.
            if json && resolve_config {
                return Err(tessera_core::Error::Invalid(
                    "--resolve-config cannot be combined with --json: --json is exactly the sealed \
                     manifest, and the resolved config is not part of it. Use one or the other."
                        .into(),
                ));
            }
            let mut r = open_local_or_url(&file)?;
            // Deep-verify (opt-in): re-hash every payload before rendering, so a corrupt file
            // errors out here instead of printing a clean-looking summary (#268). Bounded RSS.
            if verify {
                r.verify_payloads(&file.display().to_string())?;
            }
            // `--json`: the sealed manifest's fields. #417's motivation was that reading a sealed
            // `generation` meant a `zipfile` + `json` Python one-liner; this is that escape hatch,
            // typed and supported, so provenance is scriptable without the container internals.
            if json {
                println!("{}", serde_json::to_string_pretty(r.manifest())?);
                return Ok(());
            }
            // Resolve BEFORE printing anything: an unresolvable `config_ref` must fail cleanly, not
            // half-render a summary and then error partway down it. Needs `&mut r`, so it also has to
            // happen before `m` takes its immutable borrow for the rest of the render.
            let resolved = resolve_config
                .then(|| resolved_config_lines(r.as_mut(), &file, full))
                .transpose()?;
            let m = r.manifest();
            println!("tessera {} · product={}", m.tessera_version, m.product);
            println!("id            {}", m.id);
            println!("name          {}", m.name);
            println!("timestamp     {}", m.timestamp);
            // ADR-0058 §1/§2, the operator surface (#417): who/what made this, and with what recipe.
            // Both are sealed into `manifest_hash`, so what is printed here is tamper-evident.
            if let Some(p) = &m.producer {
                for line in nav::producer_lines(p) {
                    println!("{line}");
                }
            }
            if let Some(g) = &m.generation {
                for line in nav::generation_lines(g, full) {
                    println!("{line}");
                }
            }
            // `generation_lines` printed the recipe; these are the dereferenced `config_ref` lines
            // resolved above (#452 part 1).
            for line in resolved.into_iter().flatten() {
                println!("{line}");
            }
            if let Some(s) = &m.study {
                println!("study         {s}");
            }
            println!("content_hash  {}", m.content_hash.as_deref().unwrap_or("-"));
            println!(
                "manifest_hash {}",
                m.manifest_hash.as_deref().unwrap_or("-")
            );
            if verify {
                println!(
                    "integrity     verified✓ ({} block payloads re-hashed)",
                    m.blocks.len()
                );
            }
            println!("blocks        {}", m.blocks.len());
            for b in &m.blocks {
                // A derived block (ADR-0028 §4) is sealed but no leaf of `content_hash`: say so.
                let class = if b.is_primary() { "" } else { "  derived" };
                println!(
                    "  - {:<20} {:<6?} {}{class}",
                    b.name,
                    b.kind,
                    b.digest.as_deref().unwrap_or("-")
                );
                if let Some(line) = nav::table_codec_line(b) {
                    println!("{line}");
                }
            }
            if !m.sources.is_empty() {
                println!("sources       {}", m.sources.len());
                for s in &m.sources {
                    // The edge's `content_hash` is the integrity link (source merkle root for
                    // `ingested_from`; parent `manifest_hash` / spec_hash for derived/spec edges).
                    let integrity = s
                        .content_hash
                        .as_deref()
                        .map(|h| format!("  [{}]", nav::short_hash(h)))
                        .unwrap_or_default();
                    println!(
                        "  - {} <- {}{integrity}",
                        s.role,
                        nav::compact_reference(&s.reference, full)
                    );
                }
            }
            Ok(())
        }
        Cmd::Provenance {
            file,
            search,
            collection,
            depth,
            json,
            full,
            require_complete,
        } => {
            let opts = provenance::Opts {
                collection,
                search,
                depth,
                json,
                full,
            };
            let mut out = std::io::stdout().lock();
            let verdict = provenance::run(&file, &opts, &mut out)?;
            // The chain is already rendered either way, so these only decide the exit code — the operator
            // sees WHICH hops are unproven rather than just that something is. A parent the chain NEEDS
            // being unverifiable is unconditional, never a state a gate opts into checking. An incomplete
            // chain is opt-in, because resolving one from a single directory routinely fails and a verb
            // that died on it would be useless in a pipeline. A corrupt file no edge needed is neither: it
            // is warned about on stderr, because this verb answers where one product came from, not
            // whether a whole store is healthy.
            if verdict.corrupt_parents > 0 {
                return Err(provenance::corruption_error(verdict.corrupt_parents));
            }
            if require_complete && !verdict.complete {
                return Err(provenance::incomplete_error(&file));
            }
            Ok(())
        }
        Cmd::Verify { file, workers } => {
            let label = file.display().to_string();
            // Payload half of verification: re-derive every block's digest from its stored bytes at
            // bounded RSS + typed, located errors (#268 parts 3+4). `open` already checked the seal.
            // A local `.tsra` fans the probe across the worker pool — each block is independently
            // addressable in the STORED zip (#367); a URL verifies serially (no cheap multi-handle
            // reopen). The worker count comes from the resource-cap resolver (#368/#373), so
            // `--workers` > `TESSERA_WORKERS` > `.tessera/config.toml` > machine default applies
            // here exactly as it does on ingest — one cap for the whole CLI, not a per-verb default.
            #[cfg(feature = "cloud")]
            let is_url = cloud_url(&file).is_some();
            #[cfg(not(feature = "cloud"))]
            let is_url = false;
            if is_url {
                let mut r = open_local_or_url(&file)?; // magic + manifest seal
                let n = r.manifest().blocks.len();
                r.verify_payloads(&label)?;
                warn_newer_fields(r.manifest());
                println!("OK  {label} verified ({n} blocks)");
            } else {
                let workers = resource::resolve_write_config(workers, None)?.worker_count();
                // Returns the block count (verified with L1 seal + L2 payloads) — no extra reopen.
                let n = tessera_io::verify_payloads_parallel(&file, &label, workers)?;
                // The file just verified; this re-reads only its manifest, for the warning.
                warn_newer_fields(&tessera_io::read_manifest_unverified(&file)?);
                println!("OK  {label} verified ({n} blocks)");
            }
            Ok(())
        }
        Cmd::Reidentify {
            file,
            identity,
            out,
        } => {
            // The recipient private key (`AGE-SECRET-KEY-1…`), read from disk and never logged.
            let key = std::fs::read_to_string(&identity)?;
            let mut r = Reader::open(&file)?;
            let envelope = r
                .read_aux(tessera_ingest::identity::AUX_IDENTITY_NAME)
                .map_err(|_| {
                    tessera_core::Error::Invalid(format!(
                        "{} carries no crypto-shred identity envelope (aux/{}) — was it ingested with --recipient?",
                        file.display(),
                        tessera_ingest::identity::AUX_IDENTITY_NAME
                    ))
                })?;
            let doc = tessera_ingest::identity::decrypt_identity(&envelope, &key)?;
            let json = serde_json::to_string_pretty(&doc)?;
            match out {
                Some(p) => {
                    std::fs::write(&p, json)?;
                    println!("recovered identity -> {}", p.display());
                }
                None => println!("{json}"),
            }
            Ok(())
        }
        Cmd::Shred { file } => {
            // Remove aux/identity/* in place; the seal (id/content_hash/manifest_hash) is untouched.
            tessera_io::write_aux_members(&file, &[], &["identity/"])?;
            println!("shredded identity envelope from {}", file.display());
            Ok(())
        }
        Cmd::Tree { file, full, verify } => {
            let mut out = std::io::stdout().lock();
            nav::tree(&file, full, verify, &mut out)
        }
        Cmd::Ls { file, path, full } => {
            let mut out = std::io::stdout().lock();
            nav::ls(&file, path.as_deref(), full, &mut out)
        }
        Cmd::Read {
            file,
            block,
            column,
            rows,
            head,
            tail,
            at,
            all,
            limit,
            format,
        } => {
            let fmt = nav::Format::parse(&format)?;
            // clap enforces mutual exclusion; map whichever was given to a RowSpec.
            let rows = match (rows, head, tail, at) {
                (Some(s), ..) => Some(nav::RowSpec::parse_range(&s)?),
                (_, Some(n), ..) => Some(nav::RowSpec::Head(n)),
                (_, _, Some(n), _) => Some(nav::RowSpec::Tail(n)),
                (_, _, _, Some(i)) => Some(nav::RowSpec::At(i)),
                _ => None,
            };
            let mut out = std::io::stdout().lock();
            let res = nav::read(
                nav::ReadOpts {
                    file: &file,
                    block: &block,
                    columns: column,
                    rows,
                    all,
                    limit,
                    interactive: stdout_is_terminal(),
                    format: fmt,
                },
                &mut out,
            )?;
            if res.truncated {
                eprintln!(
                    "note: showed {} of {} rows — pass --all or --rows A:B for the rest",
                    res.shown, res.total
                );
            }
            Ok(())
        }
        Cmd::Stats { file, block, json } => {
            let mut out = std::io::stdout().lock();
            nav::stats(&file, &block, json, &mut out)
        }
        Cmd::Slice {
            file,
            block,
            index,
            world,
            physical,
            format,
            limit,
            all,
            window,
        } => {
            let opts = grid_opts(format, limit, all, window.as_deref())?;
            let mut out = std::io::stdout().lock();
            let res = nav::slice(
                &file,
                &block,
                index.as_deref(),
                world.as_deref(),
                physical,
                &opts,
                &mut out,
            )?;
            grid_notes(&res);
            Ok(())
        }
        Cmd::Project {
            file,
            block,
            axis,
            mode,
            physical,
            format,
            limit,
            all,
            window,
        } => {
            let opts = grid_opts(format, limit, all, window.as_deref())?;
            let mut out = std::io::stdout().lock();
            let res = nav::project(&file, &block, &axis, &mode, physical, &opts, &mut out)?;
            grid_notes(&res);
            Ok(())
        }
        Cmd::Pyramid {
            file,
            block,
            out,
            levels,
        } => {
            let n = nav::build_pyramid(&file, &block, levels, &out)?;
            println!("wrote {} ({n} levels)", out.display());
            Ok(())
        }
        Cmd::Init { repo } => {
            let mut out = std::io::stdout().lock();
            version::init(&repo, &mut out)
        }
        Cmd::Import { repo, file } => {
            let mut out = std::io::stdout().lock();
            version::import_with_target(&repo, &file, &mut out, target)
        }
        Cmd::Commit {
            repo,
            lineage,
            set,
            add_block,
            remove_block,
        } => {
            let mut out = std::io::stdout().lock();
            version::commit(&repo, &lineage, &set, &add_block, &remove_block, &mut out)
        }
        Cmd::Log { repo, lineage } => {
            let mut out = std::io::stdout().lock();
            version::log(&repo, &lineage, &mut out)
        }
        Cmd::Diff {
            repo,
            first,
            second,
        } => {
            let mut out = std::io::stdout().lock();
            version::diff(&repo, &first, second.as_deref(), &mut out)
        }
        Cmd::Seal { repo, version, out } => {
            let mut w = std::io::stdout().lock();
            version::seal(&repo, &version, &out, &mut w)
        }
        Cmd::Publish {
            repo,
            version,
            out,
            anonymous,
        } => {
            let mut w = std::io::stdout().lock();
            version::publish(&repo, &version, &out, anonymous, &mut w)
        }
        Cmd::Forget { repo, lineage } => {
            let mut w = std::io::stdout().lock();
            version::forget(&repo, &lineage, &mut w)
        }
        Cmd::Gc { repo } => {
            let mut w = std::io::stdout().lock();
            version::gc(&repo, &mut w)
        }
        Cmd::Push {
            file,
            reference,
            plain_http,
            username,
            password,
        } => do_push(&file, &reference, plain_http, username, password),
        Cmd::Pull {
            reference,
            out,
            plain_http,
            username,
            password,
        } => do_pull(&reference, &out, plain_http, username, password),
        Cmd::Unpack { file, outdir } => {
            let m = unpack(&file, &outdir)?;
            println!(
                "unpacked {} ({} blocks) -> {}",
                m.id,
                m.blocks.len(),
                outdir.display()
            );
            Ok(())
        }
        Cmd::Pack { dir, out } => {
            pack_dir(&dir, &out)?;
            println!("packed {} -> {}", dir.display(), out.display());
            Ok(())
        }
        Cmd::Extract { file, block, out } => {
            // Stream the block in bounded memory (no whole-block Vec) — a multi-GB blob extracts
            // without buffering, and over a cloud source the zip read range-GETs just it. Stage to a
            // sibling `.part` and atomically rename only AFTER the digest verifies, so a corrupt
            // block never leaves unverified bytes at the destination path.
            //
            // Routed through `open_local_or_url` so `s3://…` / `http(s)://…` work transparently when
            // the `cloud` feature is built; without it, it's a thin wrapper over `Reader::open` so
            // local extract behaves exactly as before.
            let mut r = open_local_or_url(&file)?;
            let mut tmp = out.clone().into_os_string();
            tmp.push(".part");
            let tmp = PathBuf::from(tmp);
            let n = {
                let f = std::fs::File::create(&tmp).map_err(tessera_core::Error::from)?;
                let mut w = std::io::BufWriter::new(f);
                match r.stream_block_to(&block, &mut w).and_then(|n| {
                    std::io::Write::flush(&mut w)
                        .map(|()| n)
                        .map_err(Into::into)
                }) {
                    Ok(n) => n,
                    Err(e) => {
                        let _ = std::fs::remove_file(&tmp);
                        return Err(e);
                    }
                }
            };
            std::fs::rename(&tmp, &out).map_err(tessera_core::Error::from)?;
            println!("extracted {block} ({n} bytes) -> {}", out.display());
            Ok(())
        }
        Cmd::Schema { file, json } => {
            let r = Reader::open(&file)?;
            let m = r.manifest();
            // Prefer the schema **embedded in the file** (self-describing) over the binary's
            // registry — a sealed `.tsra` carries its own contract (obligatory since the
            // self-describing batch). `--json` dumps that embedded contract verbatim.
            // A rule from a newer format revision is shown, warned about, and blocks the final
            // validation below (#873); the typed view only displays what this build understands.
            let embedded = m
                .schema
                .as_ref()
                .map(|v| tessera_core::ProductSchema::view_of(v).map(|(s, _)| s))
                .transpose()?;
            warn_not_interpreted("embedded schema rules", &nav::schema_newer_rules(m));
            if json {
                let schema = match &m.schema {
                    Some(v) => v.clone(),
                    None => SchemaRegistry::builtin()
                        .get(&m.product)
                        .ok_or_else(|| {
                            tessera_core::Error::Invalid(format!(
                                "no schema for open-world product '{}'",
                                m.product
                            ))
                        })?
                        .to_value()?,
                };
                println!("{}", serde_json::to_string_pretty(&schema)?);
                return Ok(());
            }
            match (&embedded, SchemaRegistry::builtin().get(&m.product)) {
                (Some(s), reg) => {
                    let drift = reg
                        .filter(|r| r.version != s.version)
                        .map(|r| format!(" (registry has v{})", r.version))
                        .unwrap_or_default();
                    println!(
                        "product '{}' — embedded schema v{} ({}){drift}",
                        m.product, s.version, s.description
                    );
                }
                (None, Some(s)) => println!(
                    "product '{}' — schema v{} ({}) from the built-in registry (not embedded in this file)",
                    m.product, s.version, s.description
                ),
                (None, None) => println!(
                    "product '{}' — unknown schema (open-world: validation is permissive)",
                    m.product
                ),
            }
            // Field roster: what the schema *declares* vs what this product *carries* — so a user
            // sees the available fields (populated + missing) with their tier + PHI sensitivity,
            // not only whatever happens to be filled in. (Answers "always show the avail fields".)
            let schema = embedded
                .clone()
                .or_else(|| SchemaRegistry::builtin().get(&m.product).cloned());
            if let Some(s) = schema.filter(|s| !s.fields.is_empty()) {
                println!("fields ({} declared):", s.fields.len());
                for f in &s.fields {
                    let (mark, tier) = if f.required {
                        ('●', "required")
                    } else if f.recommended {
                        ('◐', "recommended")
                    } else {
                        ('·', "optional")
                    };
                    let sens = format!("{:?}", f.sensitivity).to_lowercase();
                    let val = match m.metadata.get(&f.id) {
                        Some(v) => format!("= {}", compact_json(v)),
                        None => match &f.default {
                            Some(d) => format!("— (default {})", compact_json(d)),
                            None => "—".to_string(),
                        },
                    };
                    println!("  {mark} {:<22} {tier:<12} {sens:<11} {val}", f.id);
                }
            }
            tessera_core::validate_manifest(m)?; // typed error naming the first missing field/block
            println!("OK  schema-valid: {}", file.display());
            Ok(())
        }
        Cmd::Ingest {
            spec,
            out,
            workers,
            ram_budget,
            auto,
            stream_threshold,
            src,
        } => {
            // `--spec` and a per-format subcommand are mutually exclusive — both routes build a
            // 1+-product `IngestSpec` and run it through the engine, so picking both would be
            // ambiguous. Clap can't express conflict-with-a-subcommand, so we enforce it here.
            if spec.is_some() && src.is_some() {
                return Err(tessera_core::Error::Invalid(
                    "tessera ingest: --spec is mutually exclusive with the per-format \
                     subcommand (dicom / ge-hdf5); pass one or the other"
                        .into(),
                ));
            }
            if let Some(spec_path) = spec {
                run_ingest_spec(IngestSpecOpts {
                    spec_path,
                    out_dir: out,
                    workers,
                    ram_budget,
                    auto,
                    stream_threshold,
                })
            } else {
                let src = src.ok_or_else(|| {
                    tessera_core::Error::Invalid(
                        "tessera ingest: pass --spec FILE or a per-format subcommand (e.g. \
                         dicom / ge-hdf5)"
                            .into(),
                    )
                })?;
                run_ingest(*src)
            }
        }
        Cmd::Export { file, format } => {
            let m = Reader::open(&file)?;
            let record = match format.as_str() {
                "ro-crate" | "rocrate" => tessera_core::export::ro_crate(m.manifest()),
                "datacite" => tessera_core::export::datacite(m.manifest()),
                other => {
                    return Err(tessera_core::Error::Invalid(format!(
                        "unknown --format '{other}' (expected ro-crate | datacite)"
                    )))
                }
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&record).map_err(tessera_core::Error::from)?
            );
            Ok(())
        }
        Cmd::Sign {
            file,
            key,
            signer,
            sidecar,
        } => {
            // Auto-detect raw-hex (keygen) vs an OpenSSH `~/.ssh/id_ed25519`; stamp the signing time.
            let (sk, key_format) = trust::load_signing_key(&key)?;
            let opts = tessera_core::signing::SignOpts {
                signer,
                signed_at: Some(trust::now_rfc3339()),
                key_format: Some(key_format.into()),
            };
            let env = if sidecar {
                tessera_io::sign_tsra_sidecar(&file, &sk, &opts)?
            } else {
                tessera_io::sign_tsra(&file, &sk, &opts)?
            };
            println!("OK  signed {}", file.display());
            if sidecar {
                println!(
                    "  sidecar   {}",
                    tessera_io::sign::sidecar_path(&file).display()
                );
            } else {
                // ADR-0042: the signature is inside the container as `aux/signatures/<key_id>.sig.json`.
                println!("  embedded  aux/signatures/{}.sig.json", env.key_id);
            }
            println!("  key_id    {}", env.key_id);
            if let Some(fmt) = &env.key_format {
                println!("  key_fmt   {fmt}");
            }
            if let Some(at) = &env.signed_at {
                println!("  signed_at {at}");
            }
            if let Some(s) = &env.signer {
                println!("  signer    {s}");
            }
            Ok(())
        }
        Cmd::Keygen { out, age } => {
            let mut w = std::io::stdout().lock();
            if age {
                trust::keygen_age(&out, &mut w)
            } else {
                trust::keygen(&out, &mut w)
            }
        }
        Cmd::Trust { action } => {
            let mut w = std::io::stdout().lock();
            // The store `add`/`remove` manage: the user store, or the repo store with `--repo`.
            let managed = |repo: bool| -> tessera_core::Result<trust::TrustStore> {
                if repo {
                    Ok(trust::TrustStore::repo())
                } else {
                    trust::TrustStore::user().ok_or_else(|| {
                        tessera_core::Error::Invalid(format!(
                            "no user config dir ($HOME/$XDG_CONFIG_HOME unset) — pass --repo \
                             to use {}",
                            trust::REPO_TRUST_DIR
                        ))
                    })
                }
            };
            let repo = matches!(
                action,
                TrustAction::Add { repo: true, .. }
                    | TrustAction::List { repo: true, .. }
                    | TrustAction::Remove { repo: true, .. }
            );
            match action {
                TrustAction::Add {
                    pubkey,
                    name,
                    signer,
                    repo,
                } => trust::add(
                    &managed(repo)?.path,
                    &pubkey,
                    &name,
                    signer.as_deref(),
                    &mut w,
                ),
                TrustAction::List { repo, trust_dir } => {
                    let stores = if repo {
                        vec![trust::TrustStore::repo()]
                    } else {
                        trust::trust_stores(&trust_dir)?
                    };
                    trust::list(&stores, &mut w)
                }
                TrustAction::Remove { target, repo } => {
                    trust::remove(&managed(repo)?, &target, &mut w)
                }
            }?;
            if repo {
                trust::repo_store_note(&mut std::io::stderr().lock())?;
            }
            Ok(())
        }
        Cmd::VerifySig {
            file,
            pubkey,
            trust_dir,
            require_signer,
        } => {
            // `--pubkey` skips the store, so resolve it (and its env/dir checks) only without one.
            let stores = match pubkey {
                Some(_) => Vec::new(),
                None => trust::trust_stores(&trust_dir)?,
            };
            trust::verify_sig(
                &file,
                pubkey.as_deref(),
                require_signer.as_deref(),
                &stores,
                &mut std::io::stdout().lock(),
                &mut std::io::stderr().lock(),
            )
        }
        Cmd::Sql {
            file,
            block,
            query,
            format,
        } => do_sql(&file, &block, &query, &format),
        Cmd::Collection { action } => {
            let mut out = std::io::stdout().lock();
            match action {
                CollectionAction::Commit {
                    repo,
                    file,
                    expected,
                    members,
                    collections,
                } => repository::commit(
                    &repo,
                    &file,
                    expected.as_deref(),
                    &members,
                    &collections,
                    &mut out,
                    target,
                ),
                CollectionAction::Log {
                    repo,
                    reference,
                    history,
                } => repository::log(&repo, &reference, history, &mut out),
                CollectionAction::Diff { repo, old, new } => {
                    repository::diff(&repo, &old, &new, &mut out)
                }
                CollectionAction::New {
                    members,
                    out: dir,
                    name,
                    description,
                    schema,
                    study,
                    timestamp,
                    role,
                } => match role.as_str() {
                    "raw" | "derived" => {
                        let role = if role == "raw" {
                            tessera_core::collection::Role::Raw
                        } else {
                            tessera_core::collection::Role::Derived
                        };
                        collection::new(
                            &members,
                            &dir,
                            &name,
                            &description,
                            &schema,
                            study.as_deref(),
                            timestamp.as_deref(),
                            role,
                            &mut out,
                        )
                    }
                    other => Err(tessera_core::Error::Invalid(format!(
                        "--role must be 'raw' or 'derived', got '{other}'"
                    ))),
                },
                CollectionAction::Inspect { file } => collection::inspect(&file, &mut out),
                CollectionAction::Ls { file, full } => collection::ls(&file, full, &mut out),
                CollectionAction::Verify { file } => collection::verify(&file, &mut out),
            }
        }
        Cmd::Pin { action } => {
            let mut out = std::io::stdout().lock();
            match action {
                PinAction::Set {
                    repo,
                    name,
                    address,
                    kind,
                    expected,
                } => {
                    repository::set_pin(&repo, &name, &address, kind, expected.as_deref(), &mut out)
                }
                PinAction::Rm {
                    repo,
                    name,
                    expected,
                } => repository::remove_pin(&repo, &name, expected.as_deref(), &mut out),
                PinAction::Ls { repo } => repository::pins(&repo, &mut out),
            }
        }
        Cmd::Info { json } => info::info(json, &mut std::io::stdout().lock()),
        Cmd::Bench { action } => match action {
            BenchAction::Write {
                schema,
                rows,
                ram_budget,
                workers,
                sweep,
                auto,
                input,
                dataset,
                seed,
            } => bench::run(bench::BenchOpts {
                schema,
                rows,
                ram_budget,
                workers,
                sweep,
                auto,
                input,
                dataset,
                seed,
            }),
            #[cfg(not(feature = "hdf5"))]
            BenchAction::Compare { .. } => {
                Err(tessera_core::Error::BackendNotCompiled("hdf-compound"))
            }
            #[cfg(feature = "hdf5")]
            BenchAction::Compare {
                dataset,
                iters,
                format,
                cold,
                vol_n,
                rows,
            } => bench_compare::run(bench_compare_options::CompareOpts {
                dataset,
                iters,
                format,
                cold,
                vol_n,
                rows,
            }),
        },
    }
}

/// Parse repeatable `--meta key=value` into the product's metadata map (the config-side supply that
/// satisfies a schema's required/recommended fields). Each `value` is read by
/// [`tessera_core::canonical::parse_user_value`] — JSON, else a bare string; a JSON number a seal
/// cannot hold is refused, never kept as a string — the same convention as `commit --set`. Shared by
/// every `tessera ingest` subcommand so metadata is supplied one generic way, not per-backend flags.
///
/// Each value is then checked against the encoding and range its field declares in the built-in
/// `schema` the subcommand writes (#895), and refused naming the flag (`--meta kvp`), before
/// anything is read or written.
fn parse_meta(
    items: &[String],
    schema: &str,
) -> tessera_core::Result<std::collections::BTreeMap<String, serde_json::Value>> {
    let registry = SchemaRegistry::builtin();
    let schema = registry.get(schema);
    let mut out = std::collections::BTreeMap::new();
    for kv in items {
        let (k, v) = kv.split_once('=').ok_or_else(|| {
            tessera_core::Error::Invalid(format!("--meta expects key=value, got '{kv}'"))
        })?;
        let flag = format!("--meta {k}");
        let value = tessera_core::canonical::parse_user_value(&flag, v)?;
        if let Some(schema) = schema {
            schema.check_value(k, &value, &flag)?;
        }
        out.insert(k.to_string(), value);
    }
    Ok(out)
}

/// Compact one-line JSON render of a metadata value for the `schema` field roster (truncated).
fn compact_json(v: &serde_json::Value) -> String {
    let s = match v {
        serde_json::Value::String(s) => format!("\"{s}\""),
        other => other.to_string(),
    };
    if s.chars().count() > 48 {
        let head: String = s.chars().take(45).collect();
        format!("{head}…")
    } else {
        s
    }
}

/// `tessera push` — with the `cloud` feature, runs the in-Rust OCI distribution client; without it,
/// a clear "rebuild with --features cloud" error (the registry transport pulls reqwest).
#[cfg(feature = "cloud")]
fn do_push(
    file: &std::path::Path,
    reference: &str,
    plain_http: bool,
    username: Option<String>,
    password: Option<String>,
) -> tessera_core::Result<()> {
    let auth = username.map(|u| (u, password.unwrap_or_default()));
    let pushed = tessera_io::registry_push(file, reference, plain_http, auth)?;
    println!("pushed {} -> {pushed}", file.display());
    Ok(())
}

#[cfg(not(feature = "cloud"))]
fn do_push(
    _file: &std::path::Path,
    _reference: &str,
    _plain_http: bool,
    _username: Option<String>,
    _password: Option<String>,
) -> tessera_core::Result<()> {
    Err(tessera_core::Error::Invalid(
        "push requires the `cloud` feature — rebuild: cargo build -p tessera-cli --features cloud"
            .into(),
    ))
}

/// `tessera pull` — mirror of [`do_push`] for the pull side.
#[cfg(feature = "cloud")]
fn do_pull(
    reference: &str,
    out: &std::path::Path,
    plain_http: bool,
    username: Option<String>,
    password: Option<String>,
) -> tessera_core::Result<()> {
    let auth = username.map(|u| (u, password.unwrap_or_default()));
    tessera_io::registry_pull(reference, out, plain_http, auth)?;
    println!("pulled {reference} -> {}", out.display());
    Ok(())
}

#[cfg(not(feature = "cloud"))]
fn do_pull(
    _reference: &str,
    _out: &std::path::Path,
    _plain_http: bool,
    _username: Option<String>,
    _password: Option<String>,
) -> tessera_core::Result<()> {
    Err(tessera_core::Error::Invalid(
        "pull requires the `cloud` feature — rebuild: cargo build -p tessera-cli --features cloud"
            .into(),
    ))
}

/// `tessera sql` — with the `sql` feature, dispatches through [`crate::sql::run`] (DataFusion
/// over the block's `LogicalTableView`). Without the feature, a typed fallback error mirroring
/// `do_push` / `do_pull` — the subcommand still parses, so users get the same "rebuild with
/// --features" affordance the cloud verbs already do.
#[cfg(feature = "sql")]
fn do_sql(
    file: &std::path::Path,
    block: &str,
    query: &str,
    format: &str,
) -> tessera_core::Result<()> {
    let fmt = nav::Format::parse(format)?;
    sql::run(file, block, query, fmt)
}

#[cfg(not(feature = "sql"))]
fn do_sql(
    _file: &std::path::Path,
    _block: &str,
    _query: &str,
    _format: &str,
) -> tessera_core::Result<()> {
    Err(tessera_core::Error::Invalid(
        "sql requires the `sql` feature (pulls DataFusion) — rebuild: cargo build \
         -p tessera-cli --features sql"
            .into(),
    ))
}

/// Build a 1-product [`ingest_spec::IngestSpec`] from a per-format CLI subcommand + run it through
/// the engine. The engine writes the sealed `.tsra` to `<spec_out>/<file_name(id)>.tsra`,
/// using [`tessera_core::names::file_name`] to encode the stem; we then rename it
/// to the user-supplied `out` path (single-product subcommands speak in file paths, not directories).
/// This is the "net code delete" the per-format paths now share with the spec-driven path —
/// dispatch logic lives in one place (`engine::dispatch`), not duplicated here.
fn run_ingest(src: IngestSrc) -> tessera_core::Result<()> {
    let (spec, user_out, out_is_dir) = ingest_src_to_spec(src)?;
    let staging = tempfile::tempdir().map_err(|e| {
        tessera_core::Error::Invalid(format!("tessera ingest: create staging dir: {e}"))
    })?;
    // Resource caps (#368): the per-format subcommands expose no --workers/--ram flags, so this is
    // env > conf > for_system() — TESSERA_WORKERS / TESSERA_RAM_BUDGET and .tessera/config.toml still apply.
    let cfg = resource::resolve_write_config(None, None)?;
    let coll = engine::run(
        &spec,
        std::path::Path::new("cli-inline-spec"),
        staging.path(),
        &cfg,
        engine::DEFAULT_STREAM_THRESHOLD_BYTES,
    )?;
    // A collection-shaped source (a `.npz` archive — ADR-0056 §11) puts the whole staging tree into
    // `out` as a directory, exactly as `--spec` does. Keyed on the SOURCE KIND, not on the member count:
    // a one-member archive is still a collection, and branching on the count would make the output shape
    // depend on the data.
    if out_is_dir {
        std::fs::create_dir_all(&user_out).map_err(|e| {
            tessera_core::Error::Invalid(format!(
                "tessera ingest: create {}: {e}",
                user_out.display()
            ))
        })?;
        for entry in std::fs::read_dir(staging.path()).map_err(|e| {
            tessera_core::Error::Invalid(format!("tessera ingest: read staging: {e}"))
        })? {
            let entry = entry.map_err(|e| {
                tessera_core::Error::Invalid(format!("tessera ingest: read staging entry: {e}"))
            })?;
            let to = user_out.join(entry.file_name());
            if std::fs::rename(entry.path(), &to).is_err() {
                std::fs::copy(entry.path(), &to).map_err(|e| {
                    tessera_core::Error::Invalid(format!(
                        "tessera ingest: copy {} -> {}: {e}",
                        entry.path().display(),
                        to.display()
                    ))
                })?;
            }
        }
        let n = coll.members.len();
        println!(
            "ingested {n} product{} -> {}/ (collection {})",
            if n == 1 { "" } else { "s" },
            user_out.display(),
            coll.id
        );
        return Ok(());
    }
    // Move the single produced `.tsra` to the user's `out` path. The engine names files by the
    // shared `member_filename` SSoT (`blake3%3a<hex>.tsra`); resolve that same name here (#323).
    let member = coll.members.first().ok_or_else(|| {
        tessera_core::Error::Invalid("tessera ingest: engine produced no member".into())
    })?;
    let from = staging
        .path()
        .join(member_filename(&member.reference, MemberKind::Product));
    if let Some(parent) = user_out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                tessera_core::Error::Invalid(format!(
                    "tessera ingest: create {}: {e}",
                    parent.display()
                ))
            })?;
        }
    }
    // Try fs::rename first (atomic on the same FS); fall back to copy+remove across mountpoints
    // (the staging tempdir may live on a different filesystem than `out`).
    if std::fs::rename(&from, &user_out).is_err() {
        std::fs::copy(&from, &user_out).map_err(|e| {
            tessera_core::Error::Invalid(format!(
                "tessera ingest: copy {} -> {}: {e}",
                from.display(),
                user_out.display()
            ))
        })?;
    }
    // Report the product the manifest ACTUALLY sealed rather than the schema the spec declared: a
    // structured `.npy` is a table while its spec says `array` (ADR-0056 §1 — the file decides), and
    // telling the operator "array" would be a small lie about what they now hold.
    let sealed_product = Reader::open(&user_out)
        .map(|r| r.manifest().product.clone())
        .unwrap_or_else(|_| spec.products[0].schema.clone());
    println!(
        "ingested {} ({}) -> {}",
        member.reference,
        sealed_product,
        user_out.display()
    );
    Ok(())
}

/// Translate a per-format CLI subcommand into a 1-product spec + the caller's chosen output path.
/// Translate a per-format CLI subcommand into a spec, its output path, and **whether that path is a
/// directory**.
///
/// The third element exists because a `.npz` is a *collection* (ADR-0056 §11) however many members it
/// happens to contain. Branching on the member count instead would make the same command write a file
/// for a one-member archive and a directory for a two-member one — a shape that depends on the data.
fn ingest_src_to_spec(
    src: IngestSrc,
) -> tessera_core::Result<(ingest_spec::IngestSpec, PathBuf, bool)> {
    use ingest_spec::{
        CollectionMeta, FormatOptions, IngestSpec, ProductSpec, SpecMeta, StreamingMode,
        DEFAULT_BLOCK_PREFIX, DEFAULT_ROW_INDEX, DEFAULT_SLAB_ROWS,
    };
    use tessera_core::collection::Role;
    Ok(match src {
        IngestSrc::Dicom {
            input,
            out,
            name,
            timestamp,
            deidentify,
            recipient,
            source_label,
            meta,
        } => (
            IngestSpec {
                collection: CollectionMeta {
                    name: name.clone(),
                    description: None,
                    timestamp: timestamp.clone(),
                    study: None,
                },
                spec: SpecMeta::default(),
                products: vec![ProductSpec {
                    name,
                    role: Role::Raw,
                    schema: "recon".into(),
                    description: None,
                    derived_from: Vec::new(),
                    source_label,
                    metadata: parse_meta(&meta, "recon")?,
                    generation: None,
                    producer: None,
                    options: FormatOptions::Dicom {
                        input,
                        deidentify,
                        recipients: recipient,
                    },
                }],
            },
            out,
            false,
        ),
        IngestSrc::DicomSeries {
            inputs,
            out,
            name,
            timestamp,
            deidentify,
            recipient,
            source_label,
            meta,
            rescale_mode,
        } => (
            IngestSpec {
                collection: CollectionMeta {
                    name: name.clone(),
                    description: None,
                    timestamp: timestamp.clone(),
                    study: None,
                },
                spec: SpecMeta::default(),
                products: vec![ProductSpec {
                    name,
                    role: Role::Raw,
                    schema: "recon".into(),
                    description: None,
                    derived_from: Vec::new(),
                    source_label,
                    metadata: parse_meta(&meta, "recon")?,
                    generation: None,
                    producer: None,
                    options: FormatOptions::DicomSeries {
                        inputs,
                        deidentify,
                        recipients: recipient,
                        // Validated to one of these two by clap's `value_parser`.
                        rescale_mode: if rescale_mode == "global-int16" {
                            tessera_ingest::spec::RescaleMode::GlobalInt16
                        } else {
                            tessera_ingest::spec::RescaleMode::BitExact
                        },
                    },
                }],
            },
            out,
            false,
        ),
        IngestSrc::GeHdf5 {
            input,
            out,
            name,
            timestamp,
            dataset,
            source_label,
            meta,
            quantize,
        } => (
            IngestSpec {
                collection: CollectionMeta {
                    name: name.clone(),
                    description: None,
                    timestamp: timestamp.clone(),
                    study: None,
                },
                spec: SpecMeta::default(),
                products: vec![ProductSpec {
                    name,
                    role: Role::Raw,
                    schema: "listmode".into(),
                    description: None,
                    derived_from: Vec::new(),
                    source_label,
                    metadata: parse_meta(&meta, "listmode")?,
                    generation: None,
                    producer: None,
                    options: FormatOptions::HdfCompound {
                        input,
                        dataset,
                        row_index: DEFAULT_ROW_INDEX.into(),
                        block_prefix: DEFAULT_BLOCK_PREFIX.into(),
                        streaming: StreamingMode::Auto,
                        slab_rows: DEFAULT_SLAB_ROWS,
                        quantize,
                    },
                }],
            },
            out,
            false,
        ),
        IngestSrc::Table {
            input,
            out,
            name,
            timestamp,
            from,
            exclude,
            column,
            delimiter,
            no_header,
            null_token,
            column_meta,
            source_label,
            meta,
        } => {
            // ADR-0056 §4: magic bytes when unambiguous, explicit when not. Sniffing happens HERE, in
            // the CLI, and never in the engine — the spec records the resolved backend, so a spec is
            // never ambiguous about which decoder it meant and `spec_hash` stays a complete record.
            let from = match from {
                Some(f) => f,
                None => ingest_spec::sniff_or_explain(&input)?,
            };
            // The `--column-meta` file is read here and INLINED into the spec, rather than referenced
            // by path. ADR-0035 hashes the parsed spec into each member's `ingested_via_spec` edge, so
            // a path would make that hash a promise about a file the spec does not contain.
            let column_meta = match &column_meta {
                Some(p) => ingest_column_meta::ColumnMeta::load(p)?,
                None => ingest_column_meta::ColumnMeta::empty(),
            };
            let options = match from.as_str() {
                "parquet" => FormatOptions::Parquet {
                    input,
                    exclude,
                    column_meta,
                },
                "arrow" => FormatOptions::Arrow {
                    input,
                    exclude,
                    column_meta,
                },
                "csv" => {
                    if column.is_empty() {
                        return Err(ingest_spec::csv_needs_declarations());
                    }
                    FormatOptions::Csv {
                        input,
                        columns: column,
                        delimiter,
                        header: !no_header,
                        null_tokens: null_token,
                        exclude,
                        column_meta,
                    }
                }
                // Unreachable via clap's value_parser, but the CLI is not the only caller of this
                // function (the tests construct `IngestSrc` directly), so it stays total.
                other => {
                    return Err(tessera_core::Error::Invalid(format!(
                        "tessera ingest table: unknown --from '{other}' (expected parquet | arrow | csv)"
                    )))
                }
            };
            (
                IngestSpec {
                    collection: CollectionMeta {
                        name: name.clone(),
                        description: None,
                        timestamp: timestamp.clone(),
                        study: None,
                    },
                    spec: SpecMeta::default(),
                    products: vec![ProductSpec {
                        name,
                        role: Role::Raw,
                        // The primitive schema, always. ADR-0056 §7's laundering rule makes any other
                        // value a hard error for a generic backend, so there is nothing to choose.
                        schema: "table".into(),
                        description: None,
                        derived_from: Vec::new(),
                        source_label,
                        metadata: parse_meta(&meta, "table")?,
                        generation: None,
                        producer: None,
                        options,
                    }],
                },
                out,
                false,
            )
        }
        IngestSrc::Array {
            input,
            out,
            name,
            timestamp,
            from,
            source_label,
            meta,
        } => {
            let from = match from {
                Some(f) => f,
                None => ingest_spec::sniff_array_or_explain(&input)?,
            };
            let metadata = parse_meta(&meta, "array")?;
            let products = match from.as_str() {
                "npy" => vec![ProductSpec {
                    name: name.clone(),
                    role: Role::Raw,
                    schema: "array".into(),
                    description: None,
                    derived_from: Vec::new(),
                    source_label: source_label.clone(),
                    metadata: metadata.clone(),
                    generation: None,
                    producer: None,
                    options: FormatOptions::Npy { input },
                }],
                // A `.npz` expands into ONE PRODUCT PER MEMBER (ADR-0056 §11): the members are
                // independent arrays, not slices of one grid. The expansion happens here, naming each
                // member explicitly, so the resulting spec is an honest archival record — a spec saying
                // "everything in this archive" would have a meaning that depended on the archive.
                "npz" => {
                    let members = tessera_ingest::npy::npz_members(&input)?;
                    // §11's advisory, printed once: `arr_0` ingests fine and means nothing, so a
                    // collection of them is findable by nothing. The operator passed positional
                    // arguments to `np.savez` where keywords would have named the arrays.
                    let auto: Vec<&str> = members
                        .iter()
                        .map(String::as_str)
                        .filter(|m| tessera_ingest::npy::is_auto_generated_member_name(m))
                        .collect();
                    if !auto.is_empty() {
                        tracing::warn!(
                            target: "tessera::ingest",
                            members = %auto.join(", "),
                            "archive member(s) '{}' carry auto-generated names — they ingest fine but \
                             mean nothing, so the products will be findable by nothing. Re-save with \
                             keyword arguments (np.savez(f, energy=…)) to name them, or annotate after \
                             the fact with `tessera commit --set`.",
                            auto.join("', '")
                        );
                    }
                    members
                        .into_iter()
                        .map(|member| ProductSpec {
                            name: tessera_ingest::npy::member_product_name(&member).to_string(),
                            role: Role::Raw,
                            schema: "array".into(),
                            description: None,
                            derived_from: Vec::new(),
                            source_label: source_label.clone(),
                            metadata: metadata.clone(),
                            generation: None,
                            producer: None,
                            options: FormatOptions::NpzMember {
                                input: input.clone(),
                                member,
                            },
                        })
                        .collect()
                }
                other => {
                    return Err(tessera_core::Error::Invalid(format!(
                        "tessera ingest array: unknown --from '{other}' (expected npy | npz)"
                    )))
                }
            };
            (
                IngestSpec {
                    collection: CollectionMeta {
                        name: name.clone(),
                        description: None,
                        timestamp: timestamp.clone(),
                        study: None,
                    },
                    spec: SpecMeta::default(),
                    products,
                },
                out,
                // A `.npz` is a collection whatever its member count.
                from == "npz",
            )
        }
        IngestSrc::Blob {
            input,
            out,
            name,
            timestamp,
            media_type,
            source_label,
            meta,
        } => (
            IngestSpec {
                collection: CollectionMeta {
                    name: name.clone(),
                    description: None,
                    timestamp: timestamp.clone(),
                    study: None,
                },
                spec: SpecMeta::default(),
                products: vec![ProductSpec {
                    name,
                    role: Role::Raw,
                    schema: "blob".into(),
                    description: None,
                    derived_from: Vec::new(),
                    source_label,
                    metadata: parse_meta(&meta, "blob")?,
                    generation: None,
                    producer: None,
                    options: FormatOptions::Blob { input, media_type },
                }],
            },
            out,
            false,
        ),
    })
}

/// Options bag for the `tessera ingest --spec` runner.
struct IngestSpecOpts {
    spec_path: PathBuf,
    out_dir: Option<PathBuf>,
    workers: Option<usize>,
    ram_budget: Option<String>,
    auto: bool,
    stream_threshold: Option<String>,
}

/// Run `tessera ingest --spec FILE` — parse the spec, build the WriteConfig from runtime knobs
/// (`--workers`, `--ram-budget`, `--auto`; NEVER from the spec, per ADR-0035 hole #4), then
/// dispatch to [`engine::run`]. Prints a one-line summary per member + the sealed collection id.
fn run_ingest_spec(opts: IngestSpecOpts) -> tessera_core::Result<()> {
    let parsed = ingest_spec::parse(&opts.spec_path)?;
    let out_dir = opts.out_dir.unwrap_or_else(|| PathBuf::from("ingest-out"));
    // Resource caps (#368): flag > env > conf > default. The explicit --workers / --ram-budget are
    // the top tier; TESSERA_WORKERS / TESSERA_RAM_BUDGET and .tessera/config.toml fill in below.
    let cfg = resource::resolve_write_config(opts.workers, opts.ram_budget.as_deref())?;
    if opts.auto {
        // The honest knee model needs measured read/encode rates; without a fixture here we just
        // surface the request and stick to defaults (the bench subcommand is where the live
        // measurement lives). Promoting `--auto` to a no-op keeps the CLI shape stable without
        // pretending we measured.
        eprintln!(
            "note: --auto on `tessera ingest --spec` keeps the for_system() defaults (the \
             measured knee model lives on `tessera bench write --auto`; the spec engine has no \
             fixture to time against)"
        );
    }
    let threshold = match opts.stream_threshold {
        Some(s) => parse_byte_size(&s)?,
        None => engine::DEFAULT_STREAM_THRESHOLD_BYTES,
    };
    let coll = engine::run(&parsed, &opts.spec_path, &out_dir, &cfg, threshold)?;
    println!(
        "ingested collection {} ({} members) -> {}",
        coll.id,
        coll.members.len(),
        out_dir.display()
    );
    for m in &coll.members {
        println!(
            "  - {} -> {}",
            m.reference,
            member_filename(&m.reference, MemberKind::Product)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::block::array::{ArrayBlock, ArraySpec};
    use tessera_core::ProductBuilder;
    use tessera_io::{pack, BlockPayload};

    /// Drift guard for the grouped `--help` (#249): every real subcommand must appear in the
    /// hand-authored `HELP_TEMPLATE`, so adding a `Cmd` variant without listing it fails CI.
    #[test]
    fn every_subcommand_is_grouped_in_help() {
        use clap::CommandFactory;
        for sub in Cli::command().get_subcommands() {
            let name = sub.get_name();
            if name == "help" {
                continue; // clap's built-in, intentionally not in the grouped block
            }
            // Line-anchored (indent + name) so short names like `ls` can't false-match a substring.
            assert!(
                HELP_TEMPLATE.contains(&format!("\n  {name} ")),
                "subcommand '{name}' is missing from the grouped HELP_TEMPLATE"
            );
        }
    }

    /// A cycle below the root must fail the **verb**, not just the library (#452 review).
    ///
    /// `r → b → c → b`: the loop never revisits the root, which is exactly the shape the diamond
    /// optimisation masked — the edge closing it looked like a shared parent's second arm, so the walk
    /// returned a clean-looking chain. Rendering a malformed DAG as if it were fine is worse than any
    /// gap, so this asserts the operator surface exits nonzero.
    ///
    /// The pins are deliberately stale: content hashes make a mutually-pinned cycle unsealable, and they
    /// do not matter here. Resolution is by lineage `id`, so the descent — and therefore the cycle —
    /// happens regardless of whether each edge pinned the right version.
    #[test]
    fn a_cycle_below_the_root_fails_the_provenance_verb() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        const TS: &str = "2024-01-01T00:00:00Z";
        // Ids are hashed over the identity inputs, so each product's id is known before it is sealed —
        // which is what lets `b` and `c` name each other.
        let id_of = |name: &str| tessera_core::Manifest::new("recon", name, "d", TS).id;

        let mut written = Vec::new();
        for (name, parent) in [("r", "b"), ("b", "c"), ("c", "b")] {
            let mut b = ProductBuilder::new("recon", name, "d", TS);
            let vol = ArrayBlock::new("volume", ArraySpec::new(vec![2, 2, 2], "int16"));
            b.add_block(&vol).unwrap();
            b.add_source(
                tessera_core::provenance::Source::new("derived_from", id_of(parent))
                    .with_content_hash("blake3:staleonpurpose"),
            );
            let sealed = b.seal().unwrap();
            let path = d.join(format!("{name}.tsra"));
            pack(
                &sealed,
                &[BlockPayload::new(
                    "volume".parse().unwrap(),
                    serde_json::to_vec(&vol.spec).unwrap(),
                )],
                &path,
            )
            .unwrap();
            written.push(path);
        }

        let opts = provenance::Opts {
            collection: None,
            search: vec![],
            depth: None,
            json: false,
            full: false,
        };
        let err = provenance::run(&written[0], &opts, &mut Vec::new())
            .expect_err("r -> b -> c -> b must not walk cleanly");
        assert!(
            matches!(&err, tessera_core::Error::Invalid(m) if m.contains("cycle")),
            "expected a cycle error, got {err:?}"
        );
        assert!(
            run(Cmd::Provenance {
                file: written[0].clone(),
                search: vec![],
                collection: None,
                depth: None,
                json: false,
                full: false,
                require_complete: false,
            })
            .is_err(),
            "the verb must exit nonzero on a malformed DAG, with or without --require-complete"
        );
    }

    /// A parent an older writer sealed with an integer no seal pins (`9007199254740993`, SPEC §1, #886)
    /// is refused, and a refused product found by the search is CORRUPT, never absent at exit 0.
    #[test]
    fn a_parent_refused_for_an_inexact_integer_is_corrupt_not_missing() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let parent_path = d.join("parent.tsra");
        sample_tsra(&parent_path);
        let parent = Reader::open(&parent_path).unwrap().manifest().clone();
        let mut cb = ProductBuilder::new("recon", "child", "d", "2024-01-01T00:00:00Z");
        let vol = ArrayBlock::new("volume", ArraySpec::new(vec![4, 4, 4], "int16"));
        cb.add_block(&vol).unwrap();
        cb.add_source(
            tessera_core::provenance::Source::new("derived_from", &parent.id)
                .with_content_hash(parent.manifest_hash.clone().unwrap()),
        );
        let payload = BlockPayload::new(
            "volume".parse().unwrap(),
            serde_json::to_vec(&vol.spec).unwrap(),
        );
        pack(&cb.seal().unwrap(), &[payload], &d.join("child.tsra")).unwrap();

        edit_manifest_raw(&parent_path, |m| {
            m["metadata"]["daq_start_ns"] = serde_json::json!(9_007_199_254_740_993_u64);
        });
        assert!(matches!(
            Reader::open(&parent_path),
            Err(tessera_core::Error::InexactInteger { .. })
        ));
        let opts = provenance::Opts {
            collection: None,
            search: vec![],
            depth: None,
            json: false,
            full: false,
        };
        let mut out = Vec::new();
        let v = provenance::run(&d.join("child.tsra"), &opts, &mut out).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert_eq!(v.corrupt_parents, 1, "{text}");
        assert!(!v.complete, "{text}");
    }

    /// A pinned parent that is **corrupt** must not be reported as merely *missing* (#452 review).
    ///
    /// The two invite opposite responses. "I could not find it" sends an operator looking for another
    /// copy; "what I found does not verify" is the end of the search and the start of an incident. The
    /// discovery pass used to swallow every file `Reader::open` rejected, which collapsed the second into
    /// the first — and at exit 0, so a pipeline sailed past a tampered parent.
    #[test]
    fn a_tampered_pinned_parent_is_reported_as_corrupt_not_missing() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let parent_path = d.join("parent.tsra");
        sample_tsra(&parent_path);
        let parent = Reader::open(&parent_path).unwrap().manifest().clone();

        let mut cb = ProductBuilder::new("recon", "child", "d", "2024-01-01T00:00:00Z");
        let vol = ArrayBlock::new("volume", ArraySpec::new(vec![4, 4, 4], "int16"));
        cb.add_block(&vol).unwrap();
        cb.add_source(
            tessera_core::provenance::Source::new("derived_from", &parent.id)
                .with_content_hash(parent.manifest_hash.clone().unwrap()),
        );
        let child = cb.seal().unwrap();
        pack(
            &child,
            &[BlockPayload::new(
                "volume".parse().unwrap(),
                serde_json::to_vec(&vol.spec).unwrap(),
            )],
            &d.join("child.tsra"),
        )
        .unwrap();

        let opts = provenance::Opts {
            collection: None,
            search: vec![],
            depth: None,
            json: false,
            full: false,
        };

        // Baseline: intact sibling, chain proven, nothing corrupt.
        let mut out = Vec::new();
        let v = provenance::run(&d.join("child.tsra"), &opts, &mut out).unwrap();
        assert!(
            v.complete && v.corrupt_parents == 0,
            "{}",
            String::from_utf8_lossy(&out)
        );

        // Tamper the parent's sealed manifest: still a valid `.tsra` container (right magic, manifest
        // present), but the seal no longer covers its contents.
        tamper_manifest_metadata(&parent_path);
        assert!(
            matches!(
                Reader::open(&parent_path),
                Err(tessera_core::Error::Integrity { .. })
            ),
            "the fixture must produce a seal failure, not a container failure"
        );

        let mut out = Vec::new();
        let v = provenance::run(&d.join("child.tsra"), &opts, &mut out).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert_eq!(
            v.corrupt_parents, 1,
            "the tampered sibling IS the needed parent:\n{text}"
        );
        assert!(
            !v.complete,
            "a corrupt store is never a complete chain:\n{text}"
        );
        assert!(
            text.contains("CORRUPT") && text.contains("parent.tsra"),
            "the render must name the corrupt file:\n{text}"
        );
        // And it must say so ON THE EDGE that needed the parent, not only in a footnote: the hop reads
        // CORRUPT rather than "unresolved", so nobody goes hunting for a copy that is already here.
        assert!(
            text.contains("[CORRUPT]"),
            "the hop itself must be marked corrupt, not merely unresolved:\n{text}"
        );
        assert!(
            !text.contains("no product with this lineage was found"),
            "a corrupt parent must not also be described as missing:\n{text}"
        );
        // And the exit is nonzero WITHOUT --require-complete: corruption is not opt-in.
        assert!(
            run(Cmd::Provenance {
                file: d.join("child.tsra"),
                search: vec![],
                collection: None,
                depth: None,
                json: false,
                full: false,
                require_complete: false,
            })
            .is_err(),
            "a corrupt candidate must fail the verb on its own"
        );

        // A corrupt file NO edge needed must not fail the verb. `provenance` answers "where did THIS come
        // from", not "is this store healthy" — failing here would make it unusable against a partly
        // damaged store and punish a product for an unrelated neighbour. It is warned about on stderr and
        // listed in `--json`; store-wide integrity is `verify`'s job.
        let bystander = d.join("bystander.tsra");
        sample_tsra(&bystander);
        tamper_manifest_metadata(&bystander);
        // Restore the real parent so the chain itself is whole again.
        sample_tsra(&parent_path);
        let mut out = Vec::new();
        let v = provenance::run(&d.join("child.tsra"), &opts, &mut out).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert_eq!(
            v.corrupt_candidates, 1,
            "the bystander is still reported:\n{text}"
        );
        assert_eq!(
            v.corrupt_parents, 0,
            "no edge needed the bystander:\n{text}"
        );
        assert!(
            v.complete,
            "an unrelated corrupt file does not break this chain:\n{text}"
        );
        run(Cmd::Provenance {
            file: d.join("child.tsra"),
            search: vec![],
            collection: None,
            depth: None,
            json: false,
            full: false,
            require_complete: true,
        })
        .expect("an off-chain corrupt file must not fail the verb, even under --require-complete");
        std::fs::remove_file(&bystander).unwrap();

        // A file that is not a Tessera product at all stays silently ignored — otherwise `--search` is
        // unusable on any real directory.
        std::fs::write(d.join("notes.tsra"), b"this is not a container").unwrap();
        std::fs::remove_file(&parent_path).unwrap();
        let mut out = Vec::new();
        let v = provenance::run(&d.join("child.tsra"), &opts, &mut out).unwrap();
        assert_eq!(
            v.corrupt_candidates, 0,
            "a file that is not a Tessera product must not be called corrupt"
        );
    }

    /// Rewrite a sealed `.tsra`'s `manifest.json` so its recorded `manifest_hash` no longer matches its
    /// contents, leaving the container itself well-formed. Repacks the zip STORED, as the format requires.
    fn tamper_manifest_metadata(path: &std::path::Path) {
        // Change sealed content while leaving `manifest_hash` as recorded.
        edit_manifest(path, |m| {
            m["description"] = serde_json::json!("edited after sealing");
        });
    }

    /// Rewrite a `.tsra`'s `manifest.json` with `edit`, keeping the recorded hashes and the container
    /// well-formed (repacked STORED). Stored as JCS again, so the edit, not a respelling, is what the
    /// reader meets.
    fn edit_manifest(path: &std::path::Path, edit: impl Fn(&mut serde_json::Value)) {
        rewrite_manifest(path, edit, |m| {
            tessera_core::canonical::to_bytes(m).unwrap()
        });
    }

    /// [`edit_manifest`] for an edit JCS refuses to encode (an integer beyond ±(2^53−1)): stored as
    /// compact `serde_json`, which writes the integer exactly. A reader refuses it at the strict parse,
    /// before the canonical check (SPEC §7 step 3), so the error is the integer's, not the spelling's.
    fn edit_manifest_raw(path: &std::path::Path, edit: impl Fn(&mut serde_json::Value)) {
        rewrite_manifest(path, edit, |m| serde_json::to_vec(m).unwrap());
    }

    fn rewrite_manifest(
        path: &std::path::Path,
        edit: impl Fn(&mut serde_json::Value),
        encode: impl Fn(&serde_json::Value) -> Vec<u8>,
    ) {
        let bytes = std::fs::read(path).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut entries = Vec::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).unwrap();
            let name = f.name().unwrap().into_owned();
            let mut buf = Vec::new();
            std::io::Read::read_to_end(&mut f, &mut buf).unwrap();
            if name == "manifest.json" {
                let mut m: serde_json::Value = serde_json::from_slice(&buf).unwrap();
                edit(&mut m);
                buf = encode(&m);
            }
            entries.push((name, buf));
        }
        let f = std::fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, buf) in entries {
            zw.start_file(name, stored).unwrap();
            std::io::Write::write_all(&mut zw, &buf).unwrap();
        }
        zw.finish().unwrap();
    }

    /// The `--require-complete` gate must tell **version skew** from **corruption** end to end, on two
    /// versions of one parent made the way a user makes them: `tessera commit`.
    ///
    /// The sequence is the real one — seal a parent, seal a child that pins it, then correct the
    /// parent's metadata in a repository and `publish` the corrected version next to the child. The
    /// child now points at a version that is no longer what is on disk. That is routine (ADR-0036: `id`
    /// is a lineage handle, `manifest_hash` the version), so `provenance` must render it as a different
    /// version, keep walking, and exit 0 — while `--require-complete` still refuses it. Reporting it as
    /// an integrity failure would cry corruption over a metadata edit.
    #[test]
    fn a_committed_second_version_of_a_parent_reads_as_skew_not_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();

        // A parent, and a child that pins the parent's seal.
        let parent_path = d.join("parent.tsra");
        sample_tsra(&parent_path);
        let parent = Reader::open(&parent_path).unwrap().manifest().clone();
        let mut cb = ProductBuilder::new("recon", "child", "d", "2024-01-01T00:00:00Z");
        let vol = ArrayBlock::new("volume", ArraySpec::new(vec![4, 4, 4], "int16"));
        cb.add_block(&vol).unwrap();
        cb.add_source(
            tessera_core::provenance::Source::new("derived_from", &parent.id)
                .with_content_hash(parent.manifest_hash.clone().unwrap()),
        );
        let child = cb.seal().unwrap();
        let handover = d.join("handover");
        std::fs::create_dir_all(&handover).unwrap();
        pack(
            &child,
            &[BlockPayload::new(
                "volume".parse().unwrap(),
                serde_json::to_vec(&vol.spec).unwrap(),
            )],
            &handover.join("child.tsra"),
        )
        .unwrap();

        // With the pinned parent beside it, the chain is proven.
        std::fs::copy(&parent_path, handover.join("parent.tsra")).unwrap();
        let opts = provenance::Opts {
            collection: None,
            search: vec![],
            depth: None,
            json: false,
            full: false,
        };
        let mut out = Vec::new();
        assert!(
            provenance::run(&handover.join("child.tsra"), &opts, &mut out)
                .unwrap()
                .complete,
            "the pinned parent is present: {}",
            String::from_utf8_lossy(&out)
        );

        // Correct the parent's metadata through the real verbs, then publish the new version over it.
        let repo = d.join("repo");
        run(Cmd::Init { repo: repo.clone() }).unwrap();
        run(Cmd::Import {
            repo: repo.clone(),
            file: parent_path.clone(),
        })
        .unwrap();
        run(Cmd::Commit {
            repo: repo.clone(),
            lineage: parent.id.clone(),
            set: vec!["tracer=FDG".to_string()],
            add_block: vec![],
            remove_block: vec![],
        })
        .unwrap();
        let tip = tessera_io::repo::Repository::open(&repo)
            .unwrap()
            .read_ref(&parent.id)
            .unwrap()
            .expect("the lineage has a tip after commit");
        assert_ne!(
            Some(tip.as_str()),
            parent.manifest_hash.as_deref(),
            "commit must produce a NEW version of the same lineage"
        );
        run(Cmd::Publish {
            repo,
            version: tip,
            out: handover.join("parent.tsra"),
            anonymous: false,
        })
        .unwrap();

        // Same lineage, different version: a rendered gap, exit-0-worthy, and NOT an integrity error.
        let mut out = Vec::new();
        let verdict = provenance::run(&handover.join("child.tsra"), &opts, &mut out).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(
            !verdict.complete,
            "the pinned version is no longer on disk:\n{text}"
        );
        assert_eq!(
            verdict.corrupt_parents, 0,
            "a superseded parent is a version difference, never corruption:\n{text}"
        );
        assert!(
            text.contains("different version"),
            "skew must be named as a version difference:\n{text}"
        );
        for forbidden in ["corrupt", "tamper", "integrity"] {
            assert!(
                !text.to_lowercase().contains(forbidden),
                "a metadata edit must not be reported as {forbidden}:\n{text}"
            );
        }
        // The child still verifies: nothing about it is corrupt, which is the whole point.
        run(Cmd::Verify {
            file: handover.join("child.tsra"),
            workers: None,
        })
        .unwrap();
    }

    /// A minimal sealed `recon` product. `pub(crate)` so sibling modules' test fixtures reuse it rather
    /// than each hand-rolling a product (the `provenance` symlink test needs a real, openable `.tsra`).
    pub(crate) fn sample_tsra(path: &std::path::Path) {
        let vol = ArrayBlock::new("volume", ArraySpec::new(vec![16, 16, 16], "int16"));
        let payload = serde_json::to_vec(&vol.spec).unwrap();
        let mut b = ProductBuilder::new("recon", "DP06", "d", "2024-01-01T00:00:00Z");
        b.add_block(&vol).unwrap();
        b.with_field("modality", serde_json::json!("CT"));
        let sealed = b.seal().unwrap();
        pack(
            &sealed,
            &[BlockPayload::new("volume".parse().unwrap(), payload)],
            path,
        )
        .unwrap();
    }

    /// #373: `tessera verify`'s parallel payload probe must take its worker count from the
    /// resource-cap resolver (#368), not from a per-verb `WriteConfig::for_system()`, so one cap
    /// governs the whole CLI. Asserts the flag tier the new `--workers` feeds, and that the verb
    /// still verifies end to end through that path.
    ///
    /// The env tier is deliberately NOT exercised by mutating `TESSERA_WORKERS`: the process
    /// environment is global, so it races every other test in this binary. `resource`'s own
    /// `precedence_is_flag_over_env_over_conf_over_default_per_field` already covers env through
    /// the pure `resolve()` seam, which is the right place for it.
    #[test]
    fn verify_worker_cap_comes_from_the_resource_resolver() {
        // The flag tier — the same call `Cmd::Verify` now makes — wins over every lower tier.
        let cfg = resource::resolve_write_config(Some(3), None).unwrap();
        assert_eq!(cfg.worker_count(), 3, "--workers must reach the resolver");

        // And with no flag it still resolves to something usable rather than panicking.
        assert!(
            resource::resolve_write_config(None, None)
                .unwrap()
                .worker_count()
                >= 1
        );

        // End to end: the verb runs over that path and still verifies.
        let dir = tempfile::tempdir().unwrap();
        let tsra = dir.path().join("p.tsra");
        sample_tsra(&tsra);
        run(Cmd::Verify {
            file: tsra.clone(),
            workers: Some(2),
        })
        .unwrap();
        run(Cmd::Verify {
            file: tsra.clone(),
            workers: None,
        })
        .unwrap();

        // ...and the flag REACHES the resolver rather than being dropped on the floor. `0` is the
        // observable probe: the resolver rejects it, while the old `WriteConfig::for_system()` path
        // (and `WriteConfig::workers`, which clamps to >= 1) would have swallowed it and verified
        // happily. So this failing is the proof of pass-through, not merely of validation.
        let err = run(Cmd::Verify {
            file: tsra,
            workers: Some(0),
        })
        .expect_err("--workers 0 must be refused through the verb, not clamped");
        let msg = err.to_string();
        assert!(
            msg.contains("--workers") && msg.contains(">= 1"),
            "error must name the flag and the bound, got: {msg}"
        );
    }

    #[test]
    fn verify_inspect_unpack_pack_all_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let tsra = dir.path().join("p.tsra");
        sample_tsra(&tsra);

        run(Cmd::Verify {
            file: tsra.clone(),
            workers: None,
        })
        .unwrap();
        run(Cmd::Inspect {
            file: tsra.clone(),
            full: false,
            verify: false,
            json: false,
            resolve_config: false,
        })
        .unwrap();
        run(Cmd::Schema {
            file: tsra.clone(),
            json: false,
        })
        .unwrap();

        let exploded = dir.path().join("exploded");
        run(Cmd::Unpack {
            file: tsra.clone(),
            outdir: exploded.clone(),
        })
        .unwrap();
        assert!(exploded.join("manifest.json").exists());
        assert!(exploded.join("blocks/volume").exists());

        let repacked = dir.path().join("repacked.tsra");
        run(Cmd::Pack {
            dir: exploded,
            out: repacked.clone(),
        })
        .unwrap();
        run(Cmd::Verify {
            file: repacked,
            workers: None,
        })
        .unwrap();
    }

    #[test]
    fn verify_rejects_a_corrupt_container() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.tsra");
        std::fs::write(&bad, b"not a zip at all").unwrap();
        assert!(run(Cmd::Verify {
            file: bad,
            workers: None
        })
        .is_err());
    }

    /// #268 parts 3+4: a corrupt block payload makes `verify` fail with a typed `BlockIntegrity`
    /// error that names the container file AND the block (not a bare `io: Invalid checksum`), and
    /// the check runs over the bounded-memory `stream_block` path (never buffering the whole block).
    #[test]
    fn verify_names_the_corrupt_block_with_a_typed_error() {
        let dir = tempfile::tempdir().unwrap();
        let tsra = dir.path().join("p.tsra");
        sample_tsra(&tsra);
        // Unpack → corrupt the block payload → repack. Repack recomputes the zip CRC over the
        // tampered bytes (so the container reads clean), but the manifest still pins the ORIGINAL
        // blake3 digest → the streamed digest check is what catches it (exercising the rich path).
        let exploded = dir.path().join("exploded");
        run(Cmd::Unpack {
            file: tsra,
            outdir: exploded.clone(),
        })
        .unwrap();
        let block = exploded.join("blocks/volume");
        let mut bytes = std::fs::read(&block).unwrap();
        bytes[0] ^= 0xff;
        std::fs::write(&block, &bytes).unwrap();
        let bad = dir.path().join("bad.tsra");
        run(Cmd::Pack {
            dir: exploded,
            out: bad.clone(),
        })
        .unwrap();

        match run(Cmd::Verify {
            file: bad,
            workers: None,
        })
        .unwrap_err()
        {
            tessera_core::Error::BlockIntegrity {
                file,
                block,
                detail,
            } => {
                assert_eq!(block, "volume", "names the corrupt block");
                assert!(
                    file.contains("bad.tsra"),
                    "names the container file: {file}"
                );
                assert!(
                    detail.contains("block_payload") || detail.contains("checksum"),
                    "carries the underlying integrity cause: {detail}"
                );
            }
            other => panic!("expected a typed BlockIntegrity error, got {other:?}"),
        }
    }

    /// #268 part 1: the `--verify` deep opt-in on `tree`/`inspect` re-hashes payloads, so a
    /// payload-corrupt file (whose seal is still valid → the fast default renders it) errors out
    /// with a typed `BlockIntegrity` instead of showing a clean-looking `sealed` view.
    #[test]
    fn deep_verify_flag_rejects_a_corrupt_block_in_tree_and_inspect() {
        let dir = tempfile::tempdir().unwrap();
        let tsra = dir.path().join("p.tsra");
        sample_tsra(&tsra);
        let exploded = dir.path().join("exploded");
        run(Cmd::Unpack {
            file: tsra,
            outdir: exploded.clone(),
        })
        .unwrap();
        let block = exploded.join("blocks/volume");
        let mut bytes = std::fs::read(&block).unwrap();
        bytes[0] ^= 0xff;
        std::fs::write(&block, &bytes).unwrap();
        let bad = dir.path().join("bad.tsra");
        run(Cmd::Pack {
            dir: exploded,
            out: bad.clone(),
        })
        .unwrap();

        // Fast default: the seal is valid, so it renders without error (no payload check).
        run(Cmd::Tree {
            file: bad.clone(),
            full: false,
            verify: false,
        })
        .unwrap();
        // --verify: the payload corruption is caught, typed + located.
        assert!(matches!(
            run(Cmd::Tree {
                file: bad.clone(),
                full: false,
                verify: true,
            }),
            Err(tessera_core::Error::BlockIntegrity { .. })
        ));
        assert!(matches!(
            run(Cmd::Inspect {
                file: bad,
                full: false,
                verify: true,
                json: false,
                resolve_config: false,
            }),
            Err(tessera_core::Error::BlockIntegrity { .. })
        ));
    }

    // Mirrors the GE 3-photon compound record (HDF5 maps by member name on read).
    #[repr(C)]
    #[derive(hdf5_metno::H5Type, Clone, Copy)]
    #[cfg(feature = "hdf5")]
    struct Rec3p {
        ms: u32,
        id: [u16; 3],
        en: [f32; 3],
        vtx: [f32; 3],
        lt: f32,
    }

    #[test]
    #[cfg(feature = "hdf5")]
    fn ingest_ge_hdf5_then_verify_and_schema() {
        let dir = tempfile::tempdir().unwrap();
        let h5 = dir.path().join("LIST.h5");
        let recs: Vec<Rec3p> = (0..50)
            .map(|k| Rec3p {
                ms: k,
                id: [k as u16, 1, 2],
                en: [511.0, 511.0, 511.0],
                vtx: [0.0, 0.0, 0.0],
                lt: 1.0,
            })
            .collect();
        let f = hdf5_metno::File::create(&h5).unwrap();
        f.new_dataset::<Rec3p>()
            .shape(recs.len())
            .create("events_3p")
            .unwrap()
            .write(&recs)
            .unwrap();
        drop(f);

        let out = dir.path().join("lm.tsra");
        run(Cmd::Ingest {
            spec: None,
            out: None,
            workers: None,
            ram_budget: None,
            auto: false,
            stream_threshold: None,
            src: Some(Box::new(IngestSrc::GeHdf5 {
                input: h5,
                out: out.clone(),
                name: "DP06-lm".into(),
                timestamp: "2024-01-01T00:00:00Z".into(),
                dataset: "events_3p".into(),
                source_label: None,
                meta: vec![],
                quantize: false,
            })),
        })
        .unwrap();

        // the ingested product verifies (seal + block digest) and is schema-valid. The engine adds
        // an `ingested_via_spec` edge on every member it produces (including the synthesised
        // 1-product spec the per-format CLI builds), so the source count goes from 1 to 2.
        run(Cmd::Verify {
            file: out.clone(),
            workers: None,
        })
        .unwrap();
        run(Cmd::Inspect {
            file: out.clone(),
            full: false,
            verify: false,
            json: false,
            resolve_config: false,
        })
        .unwrap();
        let r = Reader::open(&out).unwrap();
        assert_eq!(r.manifest().product, "listmode");
        assert_eq!(r.manifest().sources.len(), 2);
        assert!(r
            .manifest()
            .sources
            .iter()
            .any(|s| s.role == engine::SPEC_PROVENANCE_ROLE));
    }

    #[test]
    #[cfg(feature = "hdf5")]
    fn ingest_spec_seals_a_collection_and_each_member_verifies() {
        // End-to-end of `tessera ingest --spec FILE`: write a 2-product TOML over two synthetic
        // .h5 fixtures with a derived_from edge; run the CLI; assert the collection.json + both
        // member .tsra files exist + verify; assert the derived member carries the expected
        // `derived_from` + `ingested_via_spec` provenance edges.
        let dir = tempfile::tempdir().unwrap();
        let h5_a = dir.path().join("a.h5");
        let h5_b = dir.path().join("b.h5");
        for h5 in [&h5_a, &h5_b] {
            let recs: Vec<Rec3p> = (0..50)
                .map(|k| Rec3p {
                    ms: k as u32,
                    id: [k as u16, 1, 2],
                    en: [511.0, 511.0, 511.0],
                    vtx: [0.0, 0.0, 0.0],
                    lt: 1.0,
                })
                .collect();
            let f = hdf5_metno::File::create(h5).unwrap();
            f.new_dataset::<Rec3p>()
                .shape(recs.len())
                .create("events_3p")
                .unwrap()
                .write(&recs)
                .unwrap();
        }
        let spec_path = dir.path().join("spec.toml");
        let toml_text = format!(
            r#"
[collection]
name = "DP06-study"
description = "synth spec"
timestamp = "2024-01-01T00:00:00Z"
study = "DP06-2024-01"

[[product]]
name = "raw-3p"
role = "raw"
schema = "listmode"
format = "hdf-compound"
input = "{a}"
dataset = "events_3p"
streaming = "batch"

[[product]]
name = "derived-3p"
role = "derived"
schema = "listmode"
derived_from = ["raw-3p"]
format = "hdf-compound"
input = "{b}"
dataset = "events_3p"
streaming = "batch"
"#,
            a = h5_a.display(),
            b = h5_b.display()
        );
        std::fs::write(&spec_path, toml_text).unwrap();

        let out_dir = dir.path().join("out");
        run(Cmd::Ingest {
            spec: Some(spec_path.clone()),
            out: Some(out_dir.clone()),
            workers: Some(2),
            ram_budget: None,
            auto: false,
            stream_threshold: None,
            src: None,
        })
        .unwrap();

        // 1. collection.json exists + verifies against its collection.seal.
        let coll = tessera_io::stored::read_collection(&out_dir.join("collection.json")).unwrap();
        assert_eq!(coll.members.len(), 2);
        assert_eq!(coll.study.as_deref(), Some("DP06-2024-01"));

        // 2. every member's .tsra exists + verifies + carries the expected spec edge.
        for m in &coll.members {
            let p = out_dir.join(member_filename(&m.reference, MemberKind::Product));
            assert!(p.exists(), "missing {}", p.display());
            run(Cmd::Verify {
                file: p.clone(),
                workers: None,
            })
            .unwrap();
            let r = Reader::open(&p).unwrap();
            assert!(r
                .manifest()
                .sources
                .iter()
                .any(|s| s.role == engine::SPEC_PROVENANCE_ROLE));
        }

        // 2b. #323: the COLLECTION-level verb resolves every ingested member by the same sanitized
        // name the engine wrote — the exact path that used to fail (`blake3:…` resolve vs `blake3_…`
        // write). This is the ingest --spec → `collection verify` round-trip the bug report asked for.
        collection::verify(&out_dir.join("collection.json"), &mut Vec::new()).unwrap();

        // 3. the derived member's `derived_from` edge pins the raw's manifest_hash → chain verifies.
        let raw_id = &coll.members[0].reference;
        let derived_id = &coll.members[1].reference;
        let raw_path = out_dir.join(member_filename(raw_id, MemberKind::Product));
        let derived_path = out_dir.join(member_filename(derived_id, MemberKind::Product));
        let raw_m = Reader::open(&raw_path).unwrap().manifest().clone();
        let derived_m = Reader::open(&derived_path).unwrap().manifest().clone();
        let mut resolver: std::collections::BTreeMap<String, tessera_core::Manifest> =
            std::collections::BTreeMap::new();
        resolver.insert(raw_m.id.clone(), raw_m);
        tessera_core::provenance::verify_chain(&derived_m, &resolver).unwrap();

        // 4. determinism: a second run into a fresh dir produces the same collection identity +
        //    seal (proves --workers / --ram-budget are runtime knobs that never change bytes).
        let out2 = dir.path().join("out2");
        run(Cmd::Ingest {
            spec: Some(spec_path),
            out: Some(out2.clone()),
            workers: Some(4), // different worker count → SAME bytes
            ram_budget: None,
            auto: false,
            stream_threshold: None,
            src: None,
        })
        .unwrap();
        let coll2 = tessera_io::stored::read_collection(&out2.join("collection.json")).unwrap();
        assert_eq!(coll.id, coll2.id);
        assert_eq!(coll.content_hash, coll2.content_hash);
        assert_eq!(coll.manifest_hash, coll2.manifest_hash);
    }

    #[test]
    fn ingest_rejects_spec_and_subcommand_together() {
        // The clap conflict-with-subcommand limitation is enforced at runtime — this guards that.
        let dir = tempfile::tempdir().unwrap();
        let spec_path = dir.path().join("spec.toml");
        std::fs::write(
            &spec_path,
            "[collection]\nname = \"x\"\ntimestamp = \"2024-01-01T00:00:00Z\"\n",
        )
        .unwrap();
        let err = run(Cmd::Ingest {
            spec: Some(spec_path),
            out: None,
            workers: None,
            ram_budget: None,
            auto: false,
            stream_threshold: None,
            src: Some(Box::new(IngestSrc::Dicom {
                input: dir.path().join("nope.dcm"),
                out: dir.path().join("nope.tsra"),
                name: "x".into(),
                timestamp: "2024-01-01T00:00:00Z".into(),
                deidentify: false,
                recipient: vec![],
                source_label: None,
                meta: vec![],
            })),
        })
        .unwrap_err();
        assert!(
            format!("{err}").contains("mutually exclusive"),
            "expected mutual-exclusion error, got: {err}"
        );
    }

    #[test]
    #[cfg(feature = "dicom")]
    fn ingest_dicom_series_with_deidentify_reaches_the_de_id_read_path() {
        // The CLI `dicom-series --deidentify` variant must reach the engine's de-id path (no longer
        // a hard reject). We give it bogus input paths so the call fails INSIDE the de-id read path
        // (`read_series_deidentified` → `open_file`) — proving the wiring without DICOM fixtures.
        // The non-deid path would fail the same way at `read_series`, but with a different error: we
        // assert the failure is the DICOM open error (i.e. we reached the reader), NOT the previous
        // hard-reject "not yet supported" string.
        let dir = tempfile::tempdir().unwrap();
        let err = run(Cmd::Ingest {
            spec: None,
            out: None,
            workers: None,
            ram_budget: None,
            auto: false,
            stream_threshold: None,
            src: Some(Box::new(IngestSrc::DicomSeries {
                inputs: vec![dir.path().join("a.dcm"), dir.path().join("b.dcm")],
                out: dir.path().join("series.tsra"),
                name: "DP06-ct".into(),
                timestamp: "2024-01-01T00:00:00Z".into(),
                deidentify: true,
                recipient: vec![],
                source_label: None,
                meta: vec![],
                rescale_mode: "bit-exact".into(),
            })),
        })
        .unwrap_err();
        let msg = format!("{err}");
        assert!(
            !msg.contains("not yet supported"),
            "series-deid must no longer be rejected up-front, got: {msg}"
        );
        assert!(
            msg.contains("dicom"),
            "expected the failure to come from inside the DICOM read path, got: {msg}"
        );
    }

    /// End-to-end: `dicom-series --deidentify` over real (synthetic) DICOM slices must SEAL a recon
    /// product whose `ingested_from` reference is the `--source-label` (not the PHI-bearing paths).
    /// Proves both load-bearing changes — wired de-id AND `--source-label` — work together on the
    /// production path.
    #[test]
    #[cfg(feature = "dicom")]
    fn ingest_dicom_series_deidentify_with_source_label_seals_product() {
        use dicom::core::{DataElement, PrimitiveValue, Tag, VR};
        use dicom::object::meta::FileMetaTableBuilder;
        use dicom::object::InMemDicomObject;

        let dir = tempfile::tempdir().unwrap();
        // Two minimal CT slices, each carrying PHI.
        let write = |path: &std::path::Path, instance: i32, base: u16, patient: &str| {
            let pixels: Vec<u16> = (0..64).map(|k| base + k as u16).collect();
            let obj = InMemDicomObject::from_element_iter([
                DataElement::new(Tag(0x0008, 0x0060), VR::CS, PrimitiveValue::from("CT")),
                DataElement::new(Tag(0x0028, 0x0010), VR::US, PrimitiveValue::from(8u16)),
                DataElement::new(Tag(0x0028, 0x0011), VR::US, PrimitiveValue::from(8u16)),
                DataElement::new(
                    Tag(0x0020, 0x0013),
                    VR::IS,
                    PrimitiveValue::from(instance.to_string()),
                ),
                DataElement::new(Tag(0x0028, 0x0002), VR::US, PrimitiveValue::from(1u16)),
                DataElement::new(
                    Tag(0x0028, 0x0004),
                    VR::CS,
                    PrimitiveValue::from("MONOCHROME2"),
                ),
                DataElement::new(Tag(0x0028, 0x0100), VR::US, PrimitiveValue::from(16u16)),
                DataElement::new(Tag(0x0028, 0x0101), VR::US, PrimitiveValue::from(16u16)),
                DataElement::new(Tag(0x0028, 0x0102), VR::US, PrimitiveValue::from(15u16)),
                DataElement::new(Tag(0x0028, 0x0103), VR::US, PrimitiveValue::from(1u16)),
                DataElement::new(Tag(0x0028, 0x1052), VR::DS, PrimitiveValue::from("-1024")),
                DataElement::new(Tag(0x0028, 0x1053), VR::DS, PrimitiveValue::from("1")),
                DataElement::new(Tag(0x0010, 0x0010), VR::PN, PrimitiveValue::from(patient)),
                DataElement::new(
                    Tag(0x0010, 0x0020),
                    VR::LO,
                    PrimitiveValue::from(format!("PID-{instance}")),
                ),
                DataElement::new(
                    Tag(0x7FE0, 0x0010),
                    VR::OW,
                    PrimitiveValue::U16(pixels.into()),
                ),
            ]);
            let meta = FileMetaTableBuilder::new()
                .transfer_syntax("1.2.840.10008.1.2.1")
                .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.2")
                .media_storage_sop_instance_uid(format!("1.2.3.deid.{instance}"))
                .implementation_class_uid("1.2.826.0.1.3680043.tessera")
                .build()
                .unwrap();
            obj.with_exact_meta(meta).write_to_file(path).unwrap();
        };
        let p1 = dir.path().join("phi1.dcm");
        let p2 = dir.path().join("phi2.dcm");
        write(&p1, 1, 1000, "DOE^JOHN");
        write(&p2, 2, 2000, "DOE^JANE");

        let out = dir.path().join("series.tsra");
        run(Cmd::Ingest {
            spec: None,
            out: None,
            workers: None,
            ram_budget: None,
            auto: false,
            stream_threshold: None,
            src: Some(Box::new(IngestSrc::DicomSeries {
                inputs: vec![p1.clone(), p2.clone()],
                out: out.clone(),
                name: "DP06-ct".into(),
                timestamp: "2024-01-01T00:00:00Z".into(),
                deidentify: true,
                recipient: vec![],
                source_label: Some("DUPLET-07/CT".into()),
                meta: vec![],
                rescale_mode: "bit-exact".into(),
            })),
        })
        .unwrap();

        // The sealed product opens + verifies + carries the clean source label (NOT a slice path).
        run(Cmd::Verify {
            file: out.clone(),
            workers: None,
        })
        .unwrap();
        let m = Reader::open(&out).unwrap().manifest().clone();
        let ingested_from = m
            .sources
            .iter()
            .find(|s| s.role == "ingested_from")
            .expect("ingested_from edge on sealed manifest");
        assert_eq!(ingested_from.reference, "DUPLET-07/CT");
        assert!(
            !ingested_from
                .reference
                .contains(p1.file_name().unwrap().to_str().unwrap()),
            "PHI-bearing slice path must not appear in the sealed manifest, got: {}",
            ingested_from.reference
        );
    }

    /// Write one minimal PHI-bearing CT `.dcm` at `path` (shared by the crypto-shred tests). The
    /// patient name / id are the sentinels the tests assert never leak into the sealed product.
    #[cfg(test)]
    #[cfg(feature = "dicom")]
    fn write_phi_dcm(path: &std::path::Path, patient: &str, pid: &str) {
        use dicom::core::{DataElement, PrimitiveValue, Tag, VR};
        use dicom::object::meta::FileMetaTableBuilder;
        use dicom::object::InMemDicomObject;
        let pixels: Vec<u16> = (0..64).map(|k| 1000 + k as u16).collect();
        let obj = InMemDicomObject::from_element_iter([
            DataElement::new(Tag(0x0008, 0x0060), VR::CS, PrimitiveValue::from("CT")),
            DataElement::new(Tag(0x0028, 0x0010), VR::US, PrimitiveValue::from(8u16)),
            DataElement::new(Tag(0x0028, 0x0011), VR::US, PrimitiveValue::from(8u16)),
            DataElement::new(Tag(0x0020, 0x0013), VR::IS, PrimitiveValue::from("1")),
            DataElement::new(Tag(0x0028, 0x0002), VR::US, PrimitiveValue::from(1u16)),
            DataElement::new(
                Tag(0x0028, 0x0004),
                VR::CS,
                PrimitiveValue::from("MONOCHROME2"),
            ),
            DataElement::new(Tag(0x0028, 0x0100), VR::US, PrimitiveValue::from(16u16)),
            DataElement::new(Tag(0x0028, 0x0101), VR::US, PrimitiveValue::from(16u16)),
            DataElement::new(Tag(0x0028, 0x0102), VR::US, PrimitiveValue::from(15u16)),
            DataElement::new(Tag(0x0028, 0x0103), VR::US, PrimitiveValue::from(1u16)),
            DataElement::new(Tag(0x0028, 0x1052), VR::DS, PrimitiveValue::from("-1024")),
            DataElement::new(Tag(0x0028, 0x1053), VR::DS, PrimitiveValue::from("1")),
            DataElement::new(Tag(0x0010, 0x0010), VR::PN, PrimitiveValue::from(patient)),
            DataElement::new(Tag(0x0010, 0x0020), VR::LO, PrimitiveValue::from(pid)),
            DataElement::new(
                Tag(0x7FE0, 0x0010),
                VR::OW,
                PrimitiveValue::U16(pixels.into()),
            ),
        ]);
        let meta = FileMetaTableBuilder::new()
            .transfer_syntax("1.2.840.10008.1.2.1")
            .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.2")
            .media_storage_sop_instance_uid("1.2.3.cs.1")
            .implementation_class_uid("1.2.826.0.1.3680043.tessera")
            .build()
            .unwrap();
        obj.with_exact_meta(meta).write_to_file(path).unwrap();
    }

    /// `ingest dicom` over a slice whose curated KVP or RescaleSlope is `1E16` (beyond what a sealed
    /// JSON number holds) fails naming the tag and its text, and leaves no output file (#886 review).
    #[test]
    #[cfg(feature = "dicom")]
    fn ingest_dicom_refuses_a_curated_number_a_seal_cannot_hold_and_writes_nothing() {
        use dicom::core::{DataElement, PrimitiveValue, Tag, VR};
        let dir = tempfile::tempdir().unwrap();
        for (tag, keyword) in [
            (Tag(0x0018, 0x0060), "KVP"),
            (Tag(0x0028, 0x1053), "RescaleSlope"),
        ] {
            let dcm = dir.path().join(format!("{keyword}.dcm"));
            write_phi_dcm(&dcm, "DOE^JOHN", "PID-1");
            let mut obj = dicom::object::open_file(&dcm).unwrap();
            obj.put(DataElement::new(tag, VR::DS, PrimitiveValue::from("1E16")));
            obj.write_to_file(&dcm).unwrap();
            let out = dir.path().join(format!("{keyword}.tsra"));
            let err = run(Cmd::Ingest {
                spec: None,
                out: None,
                workers: None,
                ram_budget: None,
                auto: false,
                stream_threshold: None,
                src: Some(Box::new(IngestSrc::Dicom {
                    input: dcm,
                    out: out.clone(),
                    name: "ct".into(),
                    timestamp: "2024-01-01T00:00:00Z".into(),
                    deidentify: true,
                    recipient: vec![],
                    source_label: Some("STUDY-1/CT".into()),
                    meta: vec![],
                })),
            })
            .unwrap_err();
            assert_eq!(
                err.to_string(),
                format!(
                    "invalid product: dicom: {tag} {keyword} = \"1E16\" is outside the range a \
                     sealed JSON number can hold (±(2^53−1), I-JSON RFC 7493 §2.2)"
                )
            );
            assert!(
                !out.exists(),
                "a refused ingest leaves no {}",
                out.display()
            );
        }
    }

    /// `ingest dicom` holds the source's numbers and the operator's `--meta` to the ranges the `recon`
    /// schema declares (#895): a curated KVP of 5000 kV is refused naming the tag and its text, a
    /// `--meta kvp=5000` naming the flag, both before any output exists; an in-range `--meta` seals.
    #[test]
    #[cfg(feature = "dicom")]
    fn ingest_dicom_refuses_a_value_outside_its_schema_range_naming_its_source() {
        use dicom::core::{DataElement, PrimitiveValue, Tag, VR};
        let dir = tempfile::tempdir().unwrap();
        let ingest = |dcm: &std::path::Path, out: &std::path::Path, meta: Vec<String>| {
            run(Cmd::Ingest {
                spec: None,
                out: None,
                workers: None,
                ram_budget: None,
                auto: false,
                stream_threshold: None,
                src: Some(Box::new(IngestSrc::Dicom {
                    input: dcm.to_path_buf(),
                    out: out.to_path_buf(),
                    name: "ct".into(),
                    timestamp: "2024-01-01T00:00:00Z".into(),
                    deidentify: true,
                    recipient: vec![],
                    source_label: Some("STUDY-1/CT".into()),
                    meta,
                })),
            })
        };
        let plain = dir.path().join("plain.dcm");
        write_phi_dcm(&plain, "DOE^JOHN", "PID-1");
        let high = dir.path().join("high.dcm");
        write_phi_dcm(&high, "DOE^JOHN", "PID-1");
        let mut obj = dicom::object::open_file(&high).unwrap();
        obj.put(DataElement::new(
            Tag(0x0018, 0x0060),
            VR::DS,
            PrimitiveValue::from("5000"),
        ));
        obj.write_to_file(&high).unwrap();

        let out = dir.path().join("high.tsra");
        assert_eq!(
            ingest(&high, &out, vec![]).unwrap_err().to_string(),
            "dicom: (0018,0060) KVP = \"5000\": field 'kvp' of schema 'recon': 5000 is above its \
             maximum 1000"
        );
        assert!(
            !out.exists(),
            "a refused ingest leaves no {}",
            out.display()
        );

        let out = dir.path().join("meta.tsra");
        assert_eq!(
            ingest(&plain, &out, vec!["kvp=5000".into()])
                .unwrap_err()
                .to_string(),
            "--meta kvp: field 'kvp' of schema 'recon': 5000 is above its maximum 1000"
        );
        assert!(
            !out.exists(),
            "a refused ingest leaves no {}",
            out.display()
        );

        ingest(&plain, &out, vec!["kvp=120".into()]).unwrap();
        let m = tessera_io::Reader::open(&out).unwrap().manifest().clone();
        assert_eq!(m.metadata["kvp"], serde_json::json!(120));
    }

    /// Naive substring search over bytes (test-only; the `twoway` crate isn't a dep).
    #[cfg(feature = "dicom")]
    fn twoway_contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    /// `path` with an added extension component (`recipient.key` → `recipient.key.pub`).
    #[cfg(feature = "dicom")]
    fn with_ext(path: &std::path::Path, ext: &str) -> std::path::PathBuf {
        let mut s = path.as_os_str().to_os_string();
        s.push(".");
        s.push(ext);
        std::path::PathBuf::from(s)
    }

    /// ADR-0047 crypto-shred de-identification, end to end: the sealed product is PHI-free, yet a
    /// recipient private key recovers the full identity — and a wrong key, or a `shred`, cannot.
    #[test]
    #[cfg(feature = "dicom")]
    fn crypto_shred_deidentifies_yet_a_key_holder_can_reidentify() {
        const PHI_NAME: &str = "SHREDTEST^PATIENT";
        const PHI_ID: &str = "MRN-SHRED-42";
        let dir = tempfile::tempdir().unwrap();
        let dcm = dir.path().join("phi.dcm");
        write_phi_dcm(&dcm, PHI_NAME, PHI_ID);

        // A recipient age keypair (what `tessera keygen --age` writes).
        let key = dir.path().join("recipient.key");
        run(Cmd::Keygen {
            out: key.clone(),
            age: true,
        })
        .unwrap();
        let recipient_pub = std::fs::read_to_string(with_ext(&key, "pub"))
            .unwrap()
            .trim()
            .to_string();

        // Crypto-shred ingest.
        let shredded = dir.path().join("cs.tsra");
        run(Cmd::Ingest {
            spec: None,
            out: None,
            workers: None,
            ram_budget: None,
            auto: false,
            stream_threshold: None,
            src: Some(Box::new(IngestSrc::Dicom {
                input: dcm.clone(),
                out: shredded.clone(),
                name: "cs".into(),
                timestamp: "2024-01-01T00:00:00Z".into(),
                deidentify: false,
                recipient: vec![recipient_pub],
                source_label: Some("STUDY-1/CT".into()),
                meta: vec![],
            })),
        })
        .unwrap();

        // The sealed product verifies and is PHI-free: the whole container bytes carry no plaintext
        // patient name / id (they live only in the encrypted envelope).
        run(Cmd::Verify {
            file: shredded.clone(),
            workers: None,
        })
        .unwrap();
        let raw = std::fs::read(&shredded).unwrap();
        assert!(
            !twoway_contains(&raw, PHI_NAME.as_bytes()),
            "patient name leaked into the sealed container"
        );
        assert!(
            !twoway_contains(&raw, PHI_ID.as_bytes()),
            "patient id leaked into the sealed container"
        );
        // The identity envelope rides in aux/ (outside the seal).
        let r = Reader::open(&shredded).unwrap();
        assert!(
            r.aux_names()
                .iter()
                .any(|n| n == tessera_ingest::identity::AUX_IDENTITY_NAME),
            "aux identity envelope missing"
        );
        drop(r);

        // A key holder re-identifies: the recovered header carries the original PHI.
        let recovered = dir.path().join("recovered.json");
        run(Cmd::Reidentify {
            file: shredded.clone(),
            identity: key.clone(),
            out: Some(recovered.clone()),
        })
        .unwrap();
        let recovered_json = std::fs::read_to_string(&recovered).unwrap();
        assert!(
            recovered_json.contains(PHI_NAME),
            "re-identify lost the name"
        );
        assert!(recovered_json.contains(PHI_ID), "re-identify lost the id");

        // A different key cannot.
        let wrong = dir.path().join("wrong.key");
        run(Cmd::Keygen {
            out: wrong.clone(),
            age: true,
        })
        .unwrap();
        assert!(run(Cmd::Reidentify {
            file: shredded.clone(),
            identity: wrong,
            out: None,
        })
        .is_err());

        // Shred: the envelope is gone, the seal still verifies, and even the right key can't recover.
        run(Cmd::Shred {
            file: shredded.clone(),
        })
        .unwrap();
        run(Cmd::Verify {
            file: shredded.clone(),
            workers: None,
        })
        .unwrap();
        let r = Reader::open(&shredded).unwrap();
        assert!(
            !r.aux_names()
                .iter()
                .any(|n| n == tessera_ingest::identity::AUX_IDENTITY_NAME),
            "identity envelope survived shred"
        );
        drop(r);
        assert!(run(Cmd::Reidentify {
            file: shredded,
            identity: key,
            out: None,
        })
        .is_err());
    }

    /// ADR-0047 §3: a crypto-shred product's DATA identity (`id` + `content_hash`) is identical to a
    /// plain `--deidentify` product of the same input — the de-identified pixels + metadata are the
    /// same, and the encrypted envelope rides outside the seal. The `manifest_hash` may differ by the
    /// `ingested_via_spec` provenance edge alone: the recipient directive is recorded (auditable) in
    /// provenance, which is correct — the *data* is identical, the *provenance* honestly is not.
    #[test]
    #[cfg(feature = "dicom")]
    fn crypto_shred_seal_equals_plain_deidentify() {
        let dir = tempfile::tempdir().unwrap();
        let dcm = dir.path().join("phi.dcm");
        write_phi_dcm(&dcm, "EQ^PATIENT", "MRN-EQ-1");
        let key = dir.path().join("r.key");
        run(Cmd::Keygen {
            out: key.clone(),
            age: true,
        })
        .unwrap();
        let pubkey = std::fs::read_to_string(with_ext(&key, "pub"))
            .unwrap()
            .trim()
            .to_string();

        let ingest = |out: &std::path::Path, deidentify: bool, recipient: Vec<String>| {
            run(Cmd::Ingest {
                spec: None,
                out: None,
                workers: None,
                ram_budget: None,
                auto: false,
                stream_threshold: None,
                src: Some(Box::new(IngestSrc::Dicom {
                    input: dcm.clone(),
                    out: out.to_path_buf(),
                    name: "eq".into(),
                    timestamp: "2024-01-01T00:00:00Z".into(),
                    deidentify,
                    recipient,
                    source_label: Some("S/CT".into()),
                    meta: vec![],
                })),
            })
            .unwrap();
        };
        let cs = dir.path().join("cs.tsra");
        let deid = dir.path().join("deid.tsra");
        ingest(&cs, false, vec![pubkey]);
        ingest(&deid, true, vec![]);

        let cs_m = Reader::open(&cs).unwrap().manifest().clone();
        let deid_m = Reader::open(&deid).unwrap().manifest().clone();
        // The de-identified DATA is identical (same lineage id + same block-merkle content_hash).
        assert_eq!(cs_m.id, deid_m.id);
        assert_eq!(cs_m.content_hash, deid_m.content_hash);
        // The only seal-covered difference is the `ingested_via_spec` provenance edge (the recipient
        // directive is recorded there) — every OTHER source edge is byte-identical.
        let strip_spec = |m: &tessera_core::Manifest| {
            m.sources
                .iter()
                .filter(|s| s.role != "ingested_via_spec")
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(strip_spec(&cs_m), strip_spec(&deid_m));
        assert_eq!(cs_m.metadata, deid_m.metadata);
        assert_eq!(cs_m.extra, deid_m.extra);
    }

    #[test]
    fn export_ro_crate_and_datacite_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let tsra = dir.path().join("p.tsra");
        sample_tsra(&tsra);
        run(Cmd::Export {
            file: tsra.clone(),
            format: "ro-crate".into(),
        })
        .unwrap();
        run(Cmd::Export {
            file: tsra,
            format: "datacite".into(),
        })
        .unwrap();
    }
}
