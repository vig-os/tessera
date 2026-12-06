// The **decode-path classification** behind the ADR-0056 §6a per-lane decoder digest (#477).
//
// Two consumers share this one implementation — the library (`linked`, which runs it over the lockfile
// compiled into this crate, #979) and the gate test (which runs it over the lockfile on disk). A second
// implementation would be a second chance for the digest and the gate to disagree about what the decode
// path *is*, which is the whole defect this fixes. Until #979 `build.rs` `include!`d it as well; see
// `linked` for why the build script was the wrong place to read the lockfile.
//
// # What the digest answers, and the four ways it has got it wrong
//
// `ingest_decoder.features` answers "which decoder build interpreted these bytes". It has committed to the
// wrong slice of reality four times:
//
// 1. **One global crate list for every lane**, so adding `zip` for `.npz` moved the `manifest_hash` of
//    every parquet and csv product. A parquet seal committed to a zip library that had no part in reading
//    it.
// 2. **Only `version`, never `source`**, so a decode-path crate pinned to a git fork at the same version
//    was indistinguishable from the registry release — the one question the digest exists to answer, wrong
//    in exactly the case where someone deliberately changed a decoder.
// 3. **Most of the decode path missing.** The hand list named 10 crates; parquet's real closure holds 117
//    resolved packages, of which 43 names can change a decoded value. Absent were `thrift` and
//    `integer-encoding` (Parquet's footer and metadata format), `flatbuffers` (Arrow IPC's wire format),
//    and **every page codec** — `snap`, `zstd`, `brotli`, `flate2`, `lz4_flex`. `chrono-tz` was absent too,
//    and §6a names `chrono-tz` as hazard H1's mechanism.
// 4. **Lookup by NAME alone** — found in review of the fix for 1–3, and the same defect once more. A
//    lockfile legitimately holds several versions of one crate, and they are different code: `base64`
//    resolves at both 0.21.7 and 0.22.1 here, `parquet` depends on **0.22.1**, and a name-keyed scan
//    sealed `base64=0.21.7`. A real parquet `base64` bump would not have moved the digest. Following only
//    the first same-name package also dropped every crate reachable solely through a second version
//    (`foldhash`, `r-efi`, `rand_core`, `wasip2`, `wit-bindgen`, via the second `hashbrown`/`getrandom`).
//
// A package's identity is therefore `(name, version)` throughout, and a crate resolving at two versions on
// one decode path contributes **two** pins.
//
// # Derive the candidates, declare the membership, gate every candidate
//
// Membership **cannot** be derived, and it is worth recording that this was measured rather than
// assumed. Four successive derivations over this workspace: the full lockfile closure gives 114 crates
// for parquet (including `syn`, `cc`, `windows-*`); `cargo metadata` restricted to normal dependencies
// with proc-macro crates dropped gives 92 (`syn` survives as a normal dependency *of* a proc-macro
// crate); never descending into a proc-macro subtree gives 85; additionally cutting the
// `iana-time-zone` subtree gives 77 — still containing `hashbrown`, `bytes` and `slab`. `hashbrown` is a
// genuine runtime dependency of the Parquet reader that provably cannot change a decoded value, and
// **nothing in the dependency graph says so**. The question is semantic, so a human answers it.
//
// So the *candidate set* is derived — the lockfile closure of the crates each lane's Cargo feature
// declares — and every candidate must be classified: either executed or excluded in that lane with a reason.
// The gate test fails on an unclassified candidate, which makes the failure mode **loud**: a new
// decode-path dependency stops the build until someone decides, where before a forgotten one silently
// narrowed the claim. That inversion matters more than either list.
//
// Exclusions are **enumerated, never pattern-matched**. A `*-macro`/`*-derive` name rule read tidily and
// was wrong in kind: it would silently exclude a future crate nobody had looked at, which is the failure
// mode this gate exists to end. `seq-macro` is the cautionary case — it generates Parquet's bit-unpacking
// code, so the name pattern would have waved through something that does bear on decoding (it is excluded
// here on the narrower ground that it runs at compile time, which is a decision someone made).
//
// The candidate set is taken from `Cargo.lock` rather than `cargo metadata` on purpose: the lockfile is
// already compiled into this crate, needs no subprocess, and works in the hermetic flake check exactly as
// it does locally. It cannot distinguish dependency kinds, so the candidate net is wider than strictly
// necessary — which only makes the gate stricter, and every extra candidate is classified once and
// forgotten.

/// The pre-image's **derivation version**. Bumped whenever the composition changes, so a reader comparing
/// digests across a change sees a declared difference rather than inferring "the decoder changed".
///
/// `v1` (implicit, unprefixed) was the single global `pins=<crate>=<version>,…`. `v2` is per-lane, carries
/// each crate's source as well as its version, covers the whole decode path, and identifies a package by
/// `(name, version)` so two versions of one crate are two pins. This digest has been redefined four times,
/// and every redefinition before `v2` was silent — a version marker costs three bytes and ends that.
pub const PREIMAGE_VERSION: &str = "v2";

/// The registry whose packages are pinned by bare `name=version`, because it is the default everyone means.
const DEFAULT_REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// Cargo features that are **not** ingest lanes, even though they appear in `[features]`.
///
/// `default` is a meta-feature that forwards to the real lanes, so treating it as one would recreate the
/// global list this change removes.
// `full` and `static-hdf5` select capabilities/linkage, not independent readers.
// The legacy vendor readers do not emit `ingest_decoder` records (see spec's reserved-key
// validation); gating their availability must not introduce a new sealed recipe.
const NOT_A_LANE: &[&str] = &["default", "full", "static-hdf5", "dicom", "hdf5"];

/// One lane's version-free package-name selectors. Duplicate locked versions of a selected
/// package retain separate pins; edge-path selectors and declared roots belong to ADR-0068 step 0b.
#[derive(Debug)]
pub struct LaneClassification {
    /// Cargo capability feature naming this lane.
    pub lane: &'static str,
    /// Packages whose code can change a decoded value.
    pub executed: &'static [&'static str],
    /// Reviewed candidates outside this lane's decode path; reasons are shared by explicit opt-in.
    pub excluded: &'static [&'static str],
}

// Construct typed slices from explicit package selectors; no membership is inherited.
macro_rules! lane {
    ($lane:literal; executed: [$($executed:literal)*]; excluded: [$($excluded:literal)*]) => {
        LaneClassification { lane: $lane, executed: &[$($executed),*], excluded: &[$($excluded),*] }
    };
}

/// Lane-local decisions (ADR-0068 step 0a). No inclusion or exclusion applies implicitly to a lane.
///
/// Deliberately a Rust const with shared exclusion reasons, rather than Cargo metadata: classification
/// stays in the compiled `linked` library unit without adding a metadata parser/schema in this slice.
/// Declared-root/package resolution is #1064 (step 0b); the helper only constructs typed selector slices.
pub const LANES: &[LaneClassification] = &[
    lane!("arrow";
        executed: ["arrow-array" "arrow-buffer" "arrow-data" "arrow-ipc" "arrow-schema" "arrow-select"
            "bytemuck" "chrono" "chrono-tz" "flatbuffers" "half" "libm" "lz4_flex" "memchr" "num-bigint"
            "num-complex" "num-integer" "num-traits" "phf" "phf_shared" "twox-hash" "zstd" "zstd-safe"
            "zstd-sys"];
        excluded: ["ahash" "allocator-api2" "android_system_properties" "autocfg" "bitflags" "bumpalo"
            "bytemuck_derive" "bytes" "cc" "cfg-if" "const-random" "const-random-macro"
            "core-foundation-sys" "crunchy" "equivalent" "find-msvc-tools" "foldhash" "futures-channel"
            "futures-core" "futures-io" "futures-macro" "futures-sink" "futures-task" "futures-util"
            "getrandom" "hashbrown" "iana-time-zone" "iana-time-zone-haiku" "indexmap" "itoa"
            "jobserver" "js-sys" "libc" "log" "once_cell" "parking_lot_core" "pin-project-lite"
            "pkg-config" "ppv-lite86" "proc-macro2" "quote" "r-efi" "rand" "rand_chacha" "rand_core"
            "redox_syscall" "rustc_version" "rustversion" "semver" "serde" "serde_core" "serde_derive"
            "serde_json" "shlex" "siphasher" "slab" "smallvec" "syn" "tiny-keccak" "unicode-ident"
            "version_check" "wasi" "wasip2" "wasm-bindgen" "wasm-bindgen-macro"
            "wasm-bindgen-macro-support" "wasm-bindgen-shared" "windows-core" "windows-implement"
            "windows-interface" "windows-link" "windows-result" "windows-strings" "wit-bindgen"
            "zerocopy" "zerocopy-derive" "zmij"]),
    lane!("csv";
        executed: ["csv" "csv-core" "memchr"];
        excluded: ["itoa" "proc-macro2" "quote" "ryu" "serde_core" "serde_derive" "syn" "unicode-ident"]),
    lane!("npz";
        executed: ["adler2" "crc32fast" "flate2" "memchr" "miniz_oxide" "simd-adler32" "zip" "zlib-rs"];
        excluded: ["allocator-api2" "bitflags" "cfg-if" "cfg_aliases" "equivalent" "foldhash" "hashbrown"
            "indexmap" "libc" "nix" "typed-path"]),
    lane!("parquet";
        executed: ["adler2" "alloc-no-stdlib" "alloc-stdlib" "arrow-array" "arrow-buffer" "arrow-data"
            "arrow-ipc" "arrow-schema" "arrow-select" "base64" "brotli" "brotli-decompressor" "bytemuck"
            "byteorder" "chrono" "chrono-tz" "crc32fast" "flatbuffers" "flate2" "half"
            "integer-encoding" "libm" "lz4_flex" "memchr" "miniz_oxide" "num-bigint" "num-complex"
            "num-integer" "num-traits" "ordered-float" "parquet" "phf" "phf_shared" "simd-adler32"
            "snap" "thrift" "twox-hash" "zlib-rs" "zstd" "zstd-safe" "zstd-sys"];
        excluded: ["ahash" "allocator-api2" "android_system_properties" "autocfg" "bitflags" "bumpalo"
            "bytemuck_derive" "bytes" "cc" "cfg-if" "const-random" "const-random-macro"
            "core-foundation-sys" "crunchy" "equivalent" "find-msvc-tools" "foldhash" "futures-channel"
            "futures-core" "futures-io" "futures-macro" "futures-sink" "futures-task" "futures-util"
            "getrandom" "hashbrown" "iana-time-zone" "iana-time-zone-haiku" "indexmap" "itoa"
            "jobserver" "js-sys" "libc" "log" "once_cell" "parking_lot_core" "paste" "pin-project-lite"
            "pkg-config" "ppv-lite86" "proc-macro2" "quote" "r-efi" "rand" "rand_chacha" "rand_core"
            "redox_syscall" "rustc_version" "rustversion" "semver" "seq-macro" "serde" "serde_core"
            "serde_derive" "serde_json" "shlex" "siphasher" "slab" "smallvec" "syn" "tiny-keccak"
            "unicode-ident" "uuid" "version_check" "wasi" "wasip2" "wasm-bindgen" "wasm-bindgen-macro"
            "wasm-bindgen-macro-support" "wasm-bindgen-shared" "windows-core" "windows-implement"
            "windows-interface" "windows-link" "windows-result" "windows-strings" "wit-bindgen"
            "zerocopy" "zerocopy-derive" "zmij"]),
];

// Shared reviewed reasons are used only for explicitly listed lane-local exclusions.
const EXCLUSION_REASONS: &[(&str, &str)] = &[
    ("autocfg", "build-time probe"),
    ("cc", "build-time C compiler driver"),
    ("find-msvc-tools", "build-time toolchain lookup"),
    ("jobserver", "build-time job coordination"),
    ("paste", "compile-time token pasting"),
    ("pkg-config", "build-time library lookup"),
    ("proc-macro2", "compile-time token model"),
    ("quote", "compile-time code generation"),
    ("rustc_version", "build-time toolchain probe"),
    ("rustversion", "compile-time cfg selection"),
    ("semver", "build-time version comparison"),
    ("shlex", "build-time argument splitting"),
    ("syn", "compile-time parsing"),
    ("unicode-ident", "compile-time identifier validation"),
    ("version_check", "build-time toolchain probe"),
    ("cfg_aliases", "build-time cfg naming (nix's build script)"),
    (
        "typed-path",
        "zip's path sanitiser for `enclosed_name`/`mangled_name`/`extract`: it decides where an \
         extracted member would be WRITTEN, never which bytes it holds; we look members up by their \
         raw name and never extract",
    ),
    (
        "nix",
        "zip's macOS/BSD-only filesystem calls for `extract` (permission bits); we never extract",
    ),
    (
        "uuid",
        "thrift 0.23's type for Thrift's UUID wire type. parquet's footer and page-index reader does not \
         use the `thrift` crate's protocols at all: it decodes with its own compact codec \
         (`parquet_thrift::ThriftSliceInputProtocol`, which has no UUID field type). The `thrift` \
         crate serves only parquet's public legacy `format::*` types, which declare no UUID-typed \
         field, so its `read_uuid` (a 16-byte `Uuid::from_bytes` copy) is reached only by `skip` of an \
         unknown field, which discards the value. Parquet's UUID *logical* type is a \
         FIXED_LEN_BYTE_ARRAY page value and never touches this crate",
    ),
    (
        "seq-macro",
        "generates parquet's bit-unpacking code AT COMPILE TIME; the behaviour of what it \
         generates is parquet's own version, which IS pinned",
    ),
    (
        "bytemuck_derive",
        "derives casts at compile time; `bytemuck` itself is in the digest",
    ),
    ("const-random-macro", "compile-time seed generation"),
    ("futures-macro", "compile-time async codegen"),
    ("serde_derive", "compile-time (de)serialise codegen"),
    ("zerocopy-derive", "compile-time cast derivation"),
    ("wasm-bindgen-macro", "compile-time binding codegen"),
    ("wasm-bindgen-macro-support", "compile-time binding codegen"),
    ("wasm-bindgen-shared", "compile-time binding ABI constants"),
    ("windows-implement", "compile-time COM codegen"),
    ("windows-interface", "compile-time COM codegen"),
    ("android_system_properties", "host property lookup"),
    ("core-foundation-sys", "host API bindings"),
    (
        "iana-time-zone",
        "reads the HOST's local zone; never a value in the file",
    ),
    ("iana-time-zone-haiku", "host zone lookup"),
    ("js-sys", "host JS bindings"),
    ("libc", "host syscall bindings"),
    ("r-efi", "host UEFI bindings"),
    ("redox_syscall", "host syscall bindings"),
    ("wasi", "host WASI bindings"),
    ("wasip2", "host WASI bindings"),
    ("wit-bindgen", "host WASI component bindings"),
    ("wasm-bindgen", "host JS bindings"),
    ("windows-core", "host API bindings"),
    ("windows-link", "host library loading"),
    ("windows-result", "host error codes"),
    ("windows-strings", "host string conversion"),
    ("allocator-api2", "allocation traits"),
    ("bitflags", "typed flag sets"),
    ("bumpalo", "arena allocator"),
    ("bytes", "reference-counted byte buffer"),
    ("cfg-if", "conditional compilation"),
    ("equivalent", "key-equivalence traits"),
    ("hashbrown", "hash container"),
    (
        "indexmap",
        "insertion-ordered map. Since #386 it is also zip's name->entry index, which decides which \
         entry `by_name` returns when an archive holds two members of the same name — so the reason it \
         stays out needs to be stated rather than assumed. For a well-formed `.npz` (one entry per \
         name) it is a lookup index and no ordering question arises. For a duplicate-name archive the \
         choice is made by ZIP'S insert policy over IndexMap's documented contract, and `zip` is in \
         the digest, so a change in that policy moves the pin; indexmap altering its own overwrite or \
         ordering contract would be a semver break, not a silent bump. Our dependence on the collapse \
         is additionally pinned by `a_duplicated_npz_member_name_collapses_in_the_zip_reader`, so it \
         is caught by the suite and not only by a digest. Residual risk, stated rather than denied: a \
         within-contract behaviour change in a compatible indexmap bump could alter which duplicate \
         survives without moving any pin — confined to malformed input, and test-pinned. Elsewhere it \
         arrives via serde_json, where our manifests are JCS-canonical (sorted), so map order cannot \
         reach a sealed byte",
    ),
    ("once_cell", "lazy initialisation"),
    ("parking_lot_core", "lock primitives"),
    ("pin-project-lite", "pin projection"),
    ("slab", "slot allocator"),
    ("smallvec", "inline-capacity vector"),
    ("zerocopy", "safe transmute traits"),
    ("ahash", "hash container keying"),
    ("const-random", "compile-time hash seeds"),
    ("crunchy", "loop unrolling for the above"),
    ("foldhash", "hash container keying"),
    ("getrandom", "hash seeds"),
    (
        "rand_core",
        "getrandom 0.4's RNG traits (reached via thrift 0.23 -> uuid -> getrandom): generates \
         randomness, never reads a byte of the file",
    ),
    (
        "rand",
        "twox-hash's `random` feature (randomly seeded hasher states), which vortex 0.93 enables by \
         depending on twox-hash with default features and which feature unification turns on for the \
         twox-hash on the lz4_flex and parquet paths (#635). Both hash with seed 0 (lz4_flex's frame \
         checksums, parquet's bloom filter), never with a random state, so it generates randomness and \
         never reads a byte of the file",
    ),
    (
        "rand_chacha",
        "rand's default generator, reached only via rand above",
    ),
    (
        "ppv-lite86",
        "rand_chacha's SIMD backend, reached only via rand above",
    ),
    ("siphasher", "phf lookup hashing, not value decoding"),
    ("tiny-keccak", "const-random seeding"),
    ("futures-channel", "async plumbing"),
    ("futures-core", "async plumbing"),
    ("futures-io", "async plumbing"),
    ("futures-sink", "async plumbing"),
    ("futures-task", "async plumbing"),
    ("futures-util", "async plumbing"),
    ("itoa", "integer formatting, write path only"),
    ("ryu", "float formatting, write path only"),
    ("zmij", "float formatting, write path only"),
    ("log", "diagnostics"),
    (
        "serde",
        "chrono's optional text (de)serialisation; this reader takes raw ticks",
    ),
    (
        "serde_core",
        "serde's core traits; reaches the csv lane via `csv` and the arrow lanes via `chrono`, neither \
         for values",
    ),
    (
        "serde_json",
        "arrow's optional JSON schema form; both lanes read schema from Thrift/FlatBuffers",
    ),
];

/// A reviewed decision for one package on one lane's dependency closure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classification {
    /// The package can change a decoded value and contributes its pin to the digest.
    Executed,
    /// The package is outside the decode path, with its reviewed reason.
    Excluded(&'static str),
}

/// Is this candidate classified in this lane? `None` means no decision (or conflicting decisions).
pub fn classification(lane: &str, krate: &str) -> Option<Classification> {
    let declaration = LANES.iter().find(|d| d.lane == lane)?;
    let executed = declaration.executed.contains(&krate);
    let excluded = declaration.excluded.contains(&krate);
    match (executed, excluded) {
        (true, false) => Some(Classification::Executed),
        (false, true) => EXCLUSION_REASONS
            .iter()
            .find(|(c, _)| *c == krate)
            .map(|(_, reason)| Classification::Excluded(reason)),
        (true, true) | (false, false) => None,
    }
}

/// One resolved package from `Cargo.lock`.
///
/// Identity is `(name, version)`, never the name alone: a lockfile legitimately holds several versions of
/// one crate and they are different code. Keying by name sealed `base64=0.21.7` for a lane that depends on
/// `base64 0.22.1` (#477 review).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pkg {
    pub name: String,
    pub version: String,
    /// `registry+…` / `git+…`, or `None` for a path dependency.
    pub source: Option<String>,
    /// `(name, version)` of each dependency; the version is present when the lockfile disambiguates.
    pub deps: Vec<(String, Option<String>)>,
}

impl Pkg {
    /// This package's pin, as it appears in a pre-image.
    ///
    /// A default-registry release keeps the bare `name=version` shape, so adopting `source` moved nothing
    /// on the fork-free builds that already existed. Anything else records where it came from: a git fork,
    /// or a private registry — which would otherwise read as crates.io at the same version.
    pub fn pin(&self) -> String {
        match self.source.as_deref() {
            Some(DEFAULT_REGISTRY) => format!("{}={}", self.name, self.version),
            Some(s) => format!("{}={}@{s}", self.name, self.version),
            // `Cargo.lock` records no path for a path dependency, so there is nothing further to hash.
            // The gate refuses one on a decode path rather than pretend this is a complete identity.
            None => format!("{}={}@path", self.name, self.version),
        }
    }
}

/// Parse every `[[package]]` out of a `Cargo.lock`.
///
/// Hand-scanned rather than parsed with a TOML crate: a new dependency moves the resolved feature graph,
/// which is an ADR-0057 §5 Gate B event — a disproportionate price for reading a lockfile.
/// The shape is fixed by cargo (one key per line, no nested tables).
pub fn parse_lock(lock: &str) -> Vec<Pkg> {
    let mut out: Vec<Pkg> = Vec::new();
    let mut cur: Option<Pkg> = None;
    let mut in_deps = false;
    for line in lock.lines() {
        let t = line.trim();
        if t == "[[package]]" {
            if let Some(p) = cur.take() {
                out.push(p);
            }
            cur = Some(Pkg {
                name: String::new(),
                version: String::new(),
                source: None,
                deps: Vec::new(),
            });
            in_deps = false;
            continue;
        }
        let Some(p) = cur.as_mut() else { continue };
        if in_deps {
            if t == "]" {
                in_deps = false;
                continue;
            }
            // `"name"`, `"name version"`, or `"name version (source)"`.
            let e = t.trim_end_matches(',').trim_matches('"');
            let mut parts = e.split_whitespace();
            if let Some(n) = parts.next() {
                p.deps.push((n.to_owned(), parts.next().map(str::to_owned)));
            }
        } else if let Some(v) = t.strip_prefix("name = ") {
            p.name = v.trim_matches('"').to_owned();
        } else if let Some(v) = t.strip_prefix("version = ") {
            p.version = v.trim_matches('"').to_owned();
        } else if let Some(v) = t.strip_prefix("source = ") {
            p.source = Some(v.trim_matches('"').to_owned());
        } else if t == "dependencies = [" {
            in_deps = true;
        } else if t.starts_with('[') {
            // A non-`[[package]]` table ends the current package.
            out.extend(cur.take());
        }
    }
    out.extend(cur);
    out
}

/// Resolve one dependency edge. An entry carrying a version names it exactly; one without is unambiguous
/// by construction (cargo only omits the version when a single package has that name).
pub fn resolve<'a>(pkgs: &'a [Pkg], name: &str, version: Option<&str>) -> Option<&'a Pkg> {
    match version {
        Some(v) => pkgs.iter().find(|p| p.name == name && p.version == v),
        None => {
            let mut it = pkgs.iter().filter(|p| p.name == name);
            let first = it.next()?;
            // Ambiguous without a version: refuse to guess rather than seal an arbitrary one.
            it.next().is_none().then_some(first)
        }
    }
}

/// Every package reachable from `roots` — a lane's candidate set, keyed by `(name, version)` and sorted so
/// the pre-image depends only on what resolved, never on iteration order.
pub fn closure<'a>(pkgs: &'a [Pkg], roots: &[String]) -> Vec<&'a Pkg> {
    let mut seen: Vec<&Pkg> = Vec::new();
    let mut stack: Vec<&Pkg> = roots
        .iter()
        .filter_map(|r| resolve(pkgs, r, None))
        .collect();
    while let Some(p) = stack.pop() {
        if seen
            .iter()
            .any(|s| s.name == p.name && s.version == p.version)
        {
            continue;
        }
        seen.push(p);
        for (dn, dv) in &p.deps {
            if let Some(d) = resolve(pkgs, dn, dv.as_deref()) {
                stack.push(d);
            }
        }
    }
    seen.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    seen
}

/// The ingest lanes and the crates each one's Cargo feature declares, read from `[features]`.
///
/// Derived rather than restated: a lane is a feature whose transitive expansion enables at least one
/// `dep:`, minus [`NOT_A_LANE`] (capability/linkage selectors and legacy vendor readers).
/// Adding a decoder crate to a lane's feature therefore puts it in that lane's digest with no second
/// edit — and forgetting the second edit is how the global list drifted in the first place.
///
/// Handles a feature array spanning several lines, which a single-line scan silently truncated.
pub fn lane_roots(cargo_toml: &str) -> Vec<(String, Vec<String>)> {
    let mut table: Vec<(String, Vec<String>)> = Vec::new();
    let mut in_features = false;
    let mut pending: Option<(String, String)> = None;
    for line in cargo_toml.lines() {
        let t = line.split('#').next().unwrap_or("").trim();
        if let Some((name, acc)) = pending.as_mut() {
            acc.push_str(t);
            if acc.contains(']') {
                let (n, a) = (name.clone(), acc.clone());
                table.push((n, split_entries(&a)));
                pending = None;
            }
            continue;
        }
        if t.starts_with('[') && !t.starts_with("[[") {
            in_features = t == "[features]";
            continue;
        }
        if !in_features || t.is_empty() {
            continue;
        }
        let Some((name, rest)) = t.split_once('=') else {
            continue;
        };
        let (name, rest) = (name.trim().to_string(), rest.trim().to_string());
        if rest.contains(']') {
            table.push((name, split_entries(&rest)));
        } else {
            // The array continues on following lines.
            pending = Some((name, rest));
        }
    }

    // Expand each feature to the `dep:` crates it enables, following feature→feature edges.
    let mut lanes = Vec::new();
    for (name, _) in &table {
        if NOT_A_LANE.contains(&name.as_str()) {
            continue;
        }
        let mut deps: Vec<String> = Vec::new();
        let mut stack = vec![name.clone()];
        let mut seen: Vec<String> = Vec::new();
        while let Some(f) = stack.pop() {
            if seen.contains(&f) {
                continue;
            }
            seen.push(f.clone());
            let Some((_, entries)) = table.iter().find(|(n, _)| *n == f) else {
                continue;
            };
            for e in entries {
                if let Some(d) = e.strip_prefix("dep:") {
                    if !deps.contains(&d.to_string()) {
                        deps.push(d.to_string());
                    }
                } else if !e.contains('/') {
                    stack.push(e.clone());
                }
            }
        }
        if !deps.is_empty() {
            deps.sort();
            lanes.push((name.clone(), deps));
        }
    }
    lanes.sort();
    lanes
}

/// The quoted entries of a (possibly multi-line, now joined) feature array.
fn split_entries(s: &str) -> Vec<String> {
    s.trim()
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or("")
        .split(',')
        .map(|e| e.trim().trim_matches('"').to_string())
        .filter(|e| !e.is_empty())
        .collect()
}

/// The `v2` pre-image for one lane: every in-digest package on its decode path, with version and — unless
/// it is a plain crates.io release — its source. **One pin per resolved version**, so a crate present at
/// two versions is named twice. `lane` selects its explicit declaration in [`LANES`]; an unknown
/// lane has no pre-image.
///
/// # What is deliberately NOT in here, and why
///
/// Two things were in earlier versions of this digest and were removed, because each made `manifest_hash`
/// move for a reason that is not a difference in how the file was interpreted:
///
/// - **This crate's resolved `CARGO_FEATURE_*` set.** Whether the *CSV* lane was compiled in has nothing
///   to do with how a *Parquet* file was read — a lane that is off did not touch the bytes. Including it
///   made the format's own version identity a function of how the reader's binary was compiled.
/// - **This crate's own `CARGO_PKG_VERSION`.** The workspace version moves on every release, so sealing
///   it would make every release a conformance-corpus regeneration — re-introducing exactly the churn
///   ADR-0052 §1 / #336 removed by stamping the *format* version rather than the software version.
///
/// Both remain out. What is now *in*, and was wrongly out, is the rest of each lane's decode path: the
/// Thrift and FlatBuffers readers that parse Parquet's and Arrow IPC's own metadata, and every page codec.
pub fn lane_preimage(lock: &str, lane: &str, roots: &[String]) -> Option<String> {
    lane_preimage_in(&parse_lock(lock), lane, roots)
}

/// [`lane_preimage`] over an already-parsed lockfile, so several lanes share one parse.
pub fn lane_preimage_in(pkgs: &[Pkg], lane: &str, roots: &[String]) -> Option<String> {
    let pins: Vec<String> = closure(pkgs, roots)
        .into_iter()
        .filter(|p| classification(lane, &p.name) == Some(Classification::Executed))
        .map(Pkg::pin)
        .collect();
    if pins.is_empty() {
        return None;
    }
    Some(format!("{PREIMAGE_VERSION};pins={}", pins.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shared_exclusion_reason_is_used_by_a_lane() {
        let unused: Vec<_> = EXCLUSION_REASONS
            .iter()
            .filter(|(name, _)| !LANES.iter().any(|lane| lane.excluded.contains(name)))
            .map(|(name, _)| *name)
            .collect();
        assert!(
            unused.is_empty(),
            "unused shared exclusion reason(s): {unused:?}"
        );
    }
}
