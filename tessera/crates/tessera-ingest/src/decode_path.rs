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

/// Construct typed slices from explicit package selectors; no membership is inherited.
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

/// Inspect bare-name declarations; use [`classified`] for resolved identity decisions.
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
/// Identity is `(name, version, source)`, never the name alone: a lockfile legitimately holds several versions of
/// one crate and they are different code. Keying by name sealed `base64=0.21.7` for a lane that depends on
/// `base64 0.22.1` (#477 review).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pkg {
    /// Cargo package name, after dependency renaming.
    pub name: String,
    /// Version selected by Cargo.
    pub version: String,
    /// `registry+…` / `git+…`, or `None` for a path dependency.
    pub source: Option<String>,
    /// Locked dependency edges, including version/source disambiguators when Cargo emits them.
    pub deps: Vec<Edge>,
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
                p.deps.push(Edge {
                    name: n.to_owned(),
                    version: parts.next().map(str::to_owned),
                    source: parts
                        .next()
                        .map(|s| s.trim_start_matches('(').trim_end_matches(')').to_owned()),
                });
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

/// A lockfile dependency edge. Disambiguators come only from Cargo, never from lane selectors.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    /// Resolved package name (not a dependency alias).
    pub name: String,
    /// Version, when the lockfile needs it to distinguish packages.
    pub version: Option<String>,
    /// Source, when name and version alone do not distinguish packages.
    pub source: Option<String>,
}

pub(crate) fn refusal(package: &str, reason: &str) -> tessera_core::Error {
    tessera_core::Error::DecoderResolution {
        package: package.into(),
        reason: reason.into(),
    }
}

/// Resolve exactly one locked identity, refusing missing and ambiguous edges by package name.
pub fn resolve_edge<'a>(pkgs: &'a [Pkg], edge: &Edge) -> tessera_core::Result<&'a Pkg> {
    let mut matches = pkgs.iter().filter(|p| {
        p.name == edge.name
            && edge.version.as_ref().is_none_or(|v| &p.version == v)
            && edge
                .source
                .as_ref()
                .is_none_or(|s| p.source.as_ref() == Some(s))
    });
    let first = matches
        .next()
        .ok_or_else(|| refusal(&edge.name, "no locked identity"))?;
    if matches.next().is_some() {
        return Err(refusal(&edge.name, "ambiguous locked identity"));
    }
    Ok(first)
}

/// Resolve a package by name and optional locked version; ambiguity includes different sources.
/// Missing or ambiguous identities return a typed refusal naming the package.
pub fn resolve<'a>(
    pkgs: &'a [Pkg],
    name: &str,
    version: Option<&str>,
) -> tessera_core::Result<&'a Pkg> {
    resolve_edge(
        pkgs,
        &Edge {
            name: name.into(),
            version: version.map(str::to_owned),
            source: None,
        },
    )
}

/// Every package reachable from already-resolved roots, ordered by `(name, version, source)`.
/// Missing or ambiguous transitive edges refuse the entire closure; no candidate is silently dropped.
pub fn resolved_closure<'a>(
    pkgs: &'a [Pkg],
    roots: &[&'a Pkg],
) -> tessera_core::Result<Vec<&'a Pkg>> {
    let mut seen = Vec::new();
    let mut stack = roots.to_vec();
    while let Some(p) = stack.pop() {
        if seen.contains(&p) {
            continue;
        }
        seen.push(p);
        for edge in &p.deps {
            stack.push(resolve_edge(pkgs, edge)?);
        }
    }
    seen.sort_by(|a, b| (&a.name, &a.version, &a.source).cmp(&(&b.name, &b.version, &b.source)));
    Ok(seen)
}

/// Resolve every named root and edge; missing or ambiguous identities refuse.
pub fn closure<'a>(pkgs: &'a [Pkg], roots: &[String]) -> tessera_core::Result<Vec<&'a Pkg>> {
    let mut seen = Vec::new();
    let mut stack: Vec<_> = roots
        .iter()
        .map(|r| resolve(pkgs, r, None))
        .collect::<tessera_core::Result<_>>()?;
    while let Some(p) = stack.pop() {
        if seen.contains(&p) {
            continue;
        }
        seen.push(p);
        for edge in &p.deps {
            stack.push(resolve_edge(pkgs, edge)?);
        }
    }
    seen.sort_by(|a, b| (&a.name, &a.version, &a.source).cmp(&(&b.name, &b.version, &b.source)));
    Ok(seen)
}

/// Resolved roots retaining their manifest dependency keys, including aliases of the same identity.
pub type KeyedRoots<'a> = Vec<(String, &'a Pkg)>;

/// Resolve version-free dependency keys from optional feature roots and declared non-optional roots.
///
/// Declarations live in `[package.metadata.tessera.decode-roots]`, keyed by capability feature.
/// Workspace dependencies inherit their package name and version requirement from the workspace.
/// Manifest version requirements distinguish renamed keys against the owner's locked edges; lane
/// selectors never contain versions. Zero or multiple matching identities return `DecoderResolution`
/// naming the package. In particular, overlapping requirements cannot identify an alias uniquely:
/// Cargo.lock records package edges, not dependency keys. Source-qualified edges retain their source.
/// Manifest paths identify parse errors. Duplicate keys are removed; distinct aliases are retained.
///
pub fn declared_lane_roots<'a>(
    cargo_toml: &str,
    workspace_toml: &str,
    member_path: &std::path::Path,
    workspace_path: &std::path::Path,
    pkgs: &'a [Pkg],
) -> tessera_core::Result<Vec<(String, KeyedRoots<'a>)>> {
    let parse = |s: &str, path: &std::path::Path| {
        s.parse::<toml::Value>()
            .map_err(|e| refusal(&path.display().to_string(), &e.to_string()))
    };
    let member = parse(cargo_toml, member_path)?;
    let workspace = parse(workspace_toml, workspace_path)?;
    let name = member
        .get("package")
        .and_then(|v| v.get("name"))
        .and_then(toml::Value::as_str)
        .ok_or_else(|| refusal("Cargo.toml", "missing package.name"))?;
    let owner = resolve_edge(
        pkgs,
        &Edge {
            name: name.into(),
            version: None,
            source: None,
        },
    )?;
    let dependencies = member
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| refusal(name, "missing dependencies table"))?;
    let mut lanes = lane_roots(cargo_toml);
    if let Some(declarations) = member
        .get("package")
        .and_then(|v| v.get("metadata"))
        .and_then(|v| v.get("tessera"))
        .and_then(|v| v.get("decode-roots"))
    {
        let declarations = declarations
            .as_table()
            .ok_or_else(|| refusal(name, "decode-roots must be a table"))?;
        for (lane, entries) in declarations {
            if NOT_A_LANE.contains(&lane.as_str())
                || member.get("features").and_then(|v| v.get(lane)).is_none()
            {
                return Err(refusal(lane, "declared lane is not a capability feature"));
            }
            let position = match lanes.iter().position(|(n, _)| n == lane) {
                Some(position) => position,
                None => {
                    let position = lanes.len();
                    lanes.push((lane.clone(), Vec::new()));
                    position
                }
            };
            let roots = &mut lanes[position].1;
            for entry in entries
                .as_array()
                .ok_or_else(|| refusal(lane, "roots must be an array"))?
            {
                let key = entry
                    .as_str()
                    .ok_or_else(|| refusal(lane, "root must be a dependency key"))?;
                roots.push(key.into());
            }
        }
    }
    let mut out = Vec::new();
    for (lane, keys) in lanes {
        let mut roots = Vec::new();
        for key in keys {
            let mut dep = dependencies
                .get(&key)
                .ok_or_else(|| refusal(&key, "not a dependency key"))?;
            if dep.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                dep = workspace
                    .get("workspace")
                    .and_then(|v| v.get("dependencies"))
                    .and_then(|v| v.get(&key))
                    .ok_or_else(|| refusal(&key, "missing workspace dependency"))?;
            }
            let package = dep
                .get("package")
                .and_then(toml::Value::as_str)
                .unwrap_or(&key);
            let requirement = match dep.get("version") {
                Some(value) => Some(
                    value
                        .as_str()
                        .ok_or_else(|| refusal(package, "version must be a string"))?,
                ),
                None => dep.as_str(),
            };
            let requirement = requirement
                .map(semver::VersionReq::parse)
                .transpose()
                .map_err(|e| refusal(package, &e.to_string()))?;
            let mut matches = Vec::new();
            for edge in owner.deps.iter().filter(|edge| edge.name == package) {
                let p = resolve_edge(pkgs, edge)?;
                let version = semver::Version::parse(&p.version)
                    .map_err(|e| refusal(package, &e.to_string()))?;
                if requirement.as_ref().is_none_or(|r| r.matches(&version)) {
                    matches.push(p);
                }
            }
            if matches.len() != 1 {
                return Err(refusal(
                    package,
                    "dependency key does not identify exactly one locked edge",
                ));
            }
            if !roots.iter().any(|(existing, _)| existing == &key) {
                roots.push((key, matches[0]));
            }
        }
        roots.sort();
        out.push((lane, roots));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Resolve a version-free package name or root-keyed edge path inside a lane's candidate set.
///
/// A bare package name selects every reachable copy. Otherwise a unique dependency key selects its
/// root; a key colliding with a different package name refuses. `root/child/leaf`
/// starts at a manifest dependency key and follows named locked edges, each of which must be unique.
/// Literal versions/sources are invalid; bumps change locked identities without changing selectors.
/// Roots are supplied with their manifest dependency keys; names after the first slash are package
/// names, since Cargo.lock does not retain transitive aliases. Lane-classification wiring is #1064 part 2c.
pub fn select_packages<'a>(
    pkgs: &'a [Pkg],
    roots: &[(&str, &'a Pkg)],
    candidates: &[&'a Pkg],
    selector: &str,
) -> tessera_core::Result<Vec<&'a Pkg>> {
    let parts: Vec<_> = selector.split('/').collect();
    if parts.iter().any(|p| {
        p.is_empty()
            || !p
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }) {
        return Err(refusal(
            selector,
            "selector must contain version-free package keys",
        ));
    }
    let selected = if parts.len() == 1 {
        let named = candidates
            .iter()
            .copied()
            .filter(|p| p.name == selector)
            .collect::<Vec<_>>();
        let keyed = roots
            .iter()
            .filter(|(key, _)| *key == selector)
            .map(|(_, p)| *p)
            .collect::<Vec<_>>();
        if keyed.len() > 1 || (!named.is_empty() && keyed.iter().any(|p| p.name != selector)) {
            return Err(refusal(
                selector,
                "dependency key is ambiguous or conflicts with a package name",
            ));
        }
        if named.is_empty() {
            keyed
        } else {
            named
        }
    } else {
        let starts: Vec<_> = roots
            .iter()
            .filter(|(key, _)| *key == parts[0])
            .map(|(_, p)| *p)
            .collect();
        if starts.len() != 1 {
            return Err(refusal(selector, "root key is missing or ambiguous"));
        }
        let mut p = starts[0];
        for name in &parts[1..] {
            let edges: Vec<_> = p.deps.iter().filter(|e| &e.name == name).collect();
            if edges.len() != 1 {
                return Err(refusal(name, "edge path is missing or ambiguous"));
            }
            p = resolve_edge(pkgs, edges[0])?;
        }
        vec![p]
    };
    if selected.is_empty() || selected.iter().any(|p| !candidates.contains(p)) {
        return Err(refusal(
            selector,
            "selector is outside the lane candidate set",
        ));
    }
    Ok(selected)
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

/// Resolve every selector and require exactly one lane-local decision per candidate identity.
pub fn classified<'a>(
    pkgs: &'a [Pkg],
    roots: &[(String, &'a Pkg)],
    declaration: &LaneClassification,
) -> tessera_core::Result<Vec<(&'a Pkg, Classification)>> {
    let roots: Vec<_> = roots.iter().map(|(key, p)| (key.as_str(), *p)).collect();
    let candidates = resolved_closure(pkgs, &roots.iter().map(|(_, p)| *p).collect::<Vec<_>>())?;
    let mut out = std::collections::BTreeMap::new();
    for &selector in declaration.executed.iter().chain(declaration.excluded) {
        for p in select_packages(pkgs, &roots, &candidates, selector)? {
            let decision = if declaration.executed.contains(&selector) {
                Classification::Executed
            } else {
                EXCLUSION_REASONS
                    .iter()
                    .find(|(name, _)| *name == p.name)
                    .map(|(_, reason)| Classification::Excluded(reason))
                    .ok_or_else(|| refusal(&p.name, "missing exclusion reason"))?
            };
            if out.insert(p, decision).is_some() {
                return Err(refusal(&p.name, "conflicting lane classifications"));
            }
        }
    }
    if let Some(p) = candidates.iter().find(|p| !out.contains_key(*p)) {
        return Err(refusal(&p.name, "unclassified lane candidate"));
    }
    Ok(out.into_iter().collect())
}

/// The `v2` pre-image for one lane: every in-digest package on its decode path, with version and — unless
/// it is a plain crates.io release — its source. **One pin per resolved version**, so a crate present at
/// two versions is named twice. The declaration selects explicit membership, and every selector must resolve.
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
pub fn lane_preimage(
    pkgs: &[Pkg],
    roots: &[(String, &Pkg)],
    declaration: &LaneClassification,
) -> tessera_core::Result<String> {
    let pins = classified(pkgs, roots, declaration)?
        .into_iter()
        .filter(|(_, decision)| *decision == Classification::Executed)
        .map(|(p, _)| p.pin())
        .collect::<Vec<_>>();
    if pins.is_empty() {
        return Err(refusal(declaration.lane, "no executed packages"));
    }
    Ok(format!("{PREIMAGE_VERSION};pins={}", pins.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock_fixture() -> Vec<Pkg> {
        parse_lock(
            r#"
[[package]]
name = "reader"
version = "1.0.0"
dependencies = [
 "csv 1.4.0 (registry+https://github.com/rust-lang/crates.io-index)",
 "bridge",
]
[[package]]
name = "bridge"
version = "1.0.0"
dependencies = [
 "csv 1.4.0 (git+https://example.org/csv#abc)",
]
[[package]]
name = "csv"
version = "1.4.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "csv"
version = "1.4.0"
source = "git+https://example.org/csv#abc"
"#,
        )
    }

    fn declared_roots<'a>(
        member: &str,
        workspace: &str,
        pkgs: &'a [Pkg],
    ) -> tessera_core::Result<Vec<(String, KeyedRoots<'a>)>> {
        declared_lane_roots(
            member,
            workspace,
            std::path::Path::new("/repo/crates/reader/Cargo.toml"),
            std::path::Path::new("/repo/Cargo.toml"),
            pkgs,
        )
    }

    const DECLARED_MEMBER: &str = r#"
[package]
name = "reader"
[dependencies]
text.workspace = true
bridge = "1"
[features]
csv = ["dep:bridge"]
[package.metadata.tessera.decode-roots]
csv = ["text"]
"#;
    const DECLARED_WORKSPACE: &str = r#"
[workspace.dependencies]
text = { package = "csv", version = "1" }
"#;
    #[test]
    fn manifest_parse_errors_name_the_supplied_path() {
        let pkgs = lock_fixture();
        for (member, workspace, path) in [
            (DECLARED_MEMBER, "[", "/repo/Cargo.toml"),
            ("[", DECLARED_WORKSPACE, "/repo/crates/reader/Cargo.toml"),
        ] {
            assert!(matches!(declared_roots(member, workspace, &pkgs),
                Err(tessera_core::Error::DecoderResolution { package, .. }) if package == path));
        }
    }

    #[test]
    fn declared_only_roots_resolve_without_optional_roots() {
        let pkgs = lock_fixture();
        let member = DECLARED_MEMBER.replace("[\"dep:bridge\"]", "[]");
        let lanes = declared_roots(&member, DECLARED_WORKSPACE, &pkgs).unwrap();
        assert_eq!(lanes[0].1.len(), 1);
        assert_eq!(lanes[0].1[0].0, "text");
    }

    #[test]
    fn declared_non_optional_and_workspace_alias_roots_resolve() {
        let pkgs = lock_fixture();
        let lanes = declared_roots(DECLARED_MEMBER, DECLARED_WORKSPACE, &pkgs).unwrap();
        assert_eq!(lanes.len(), 1);
        assert_eq!(lanes[0].0, "csv");
        assert_eq!(lanes[0].1.len(), 2);
        assert!(lanes[0]
            .1
            .iter()
            .any(|(_, p)| p.name == "csv" && p.source.as_deref() == Some(DEFAULT_REGISTRY)));
        let missing = DECLARED_MEMBER.replace("[\"text\"]", "[\"absent\"]");
        let error = declared_roots(&missing, DECLARED_WORKSPACE, &pkgs).unwrap_err();
        assert!(
            matches!(&error, tessera_core::Error::DecoderResolution { package, .. } if package == "absent")
        );
        assert_eq!(
            error.failure_class(),
            tessera_core::error::FailureClass::RuleRefusal
        );
    }

    const RENAMED_MEMBER: &str = r#"
[package]
name = "reader"
[dependencies]
old.workspace = true
new = { package = "csv", version = "2" }
[features]
csv = ["dep:old"]
[package.metadata.tessera.decode-roots]
csv = ["new", "old"]
"#;
    const RENAMED_WORKSPACE: &str =
        "[workspace.dependencies]\nold = { package = 'csv', version = '1' }";

    fn renamed_fixture(version: &str) -> Vec<Pkg> {
        let mut pkgs = lock_fixture();
        let mut newer = pkgs
            .iter()
            .find(|p| p.name == "csv" && p.source.as_deref() == Some(DEFAULT_REGISTRY))
            .unwrap()
            .clone();
        newer.version = version.into();
        pkgs.push(newer);
        pkgs.iter_mut()
            .find(|p| p.name == "reader")
            .unwrap()
            .deps
            .push(Edge {
                name: "csv".into(),
                version: Some(version.into()),
                source: Some(DEFAULT_REGISTRY.into()),
            });
        pkgs
    }

    #[test]
    fn renamed_keys_resolve_multiple_versions_and_preserve_selectors() {
        for (version, requirement) in [("2.0.0", "2"), ("3.0.0", "3")] {
            let pkgs = renamed_fixture(version);
            let member =
                RENAMED_MEMBER.replace("version = \"2\"", &format!("version = {requirement:?}"));
            let lanes = declared_roots(&member, RENAMED_WORKSPACE, &pkgs).unwrap();
            let roots = lanes[0]
                .1
                .iter()
                .map(|(key, p)| (key.as_str(), *p))
                .collect::<Vec<_>>();
            assert_eq!(roots.len(), 2, "duplicate old key is deduplicated");
            let candidates =
                resolved_closure(&pkgs, &roots.iter().map(|(_, p)| *p).collect::<Vec<_>>())
                    .unwrap();
            for (key, wanted) in [("old", "1.4.0"), ("new", version)] {
                let selected = select_packages(&pkgs, &roots, &candidates, key).unwrap();
                assert_eq!(selected.len(), 1);
                assert_eq!(selected[0].version, wanted);
                assert_eq!(selected[0].source.as_deref(), Some(DEFAULT_REGISTRY));
            }
            assert_eq!(
                select_packages(&pkgs, &roots, &candidates, "csv")
                    .unwrap()
                    .len(),
                2
            );
        }
    }

    #[test]
    fn distinct_keys_for_one_locked_identity_are_retained() {
        let pkgs = renamed_fixture("2.0.0");
        let member = RENAMED_MEMBER.replace("version = \"2\"", "version = \"1\"");
        let lanes = declared_roots(&member, RENAMED_WORKSPACE, &pkgs).unwrap();
        assert_eq!(lanes[0].1.len(), 2);
        assert_ne!(lanes[0].1[0].0, lanes[0].1[1].0);
        assert_eq!(lanes[0].1[0].1, lanes[0].1[1].1);
    }

    #[test]
    fn renamed_root_refuses_a_source_ambiguous_locked_edge() {
        let mut pkgs = renamed_fixture("2.0.0");
        pkgs.iter_mut().find(|p| p.name == "reader").unwrap().deps[0].source = None;
        assert!(
            matches!(declared_roots(RENAMED_MEMBER, RENAMED_WORKSPACE, &pkgs),
            Err(tessera_core::Error::DecoderResolution { package, .. }) if package == "csv")
        );
    }

    #[test]
    fn overlapping_renamed_key_requirements_refuse_ambiguous_locked_edges() {
        let pkgs = renamed_fixture("2.0.0");
        let member = RENAMED_MEMBER.replace("version = \"2\"", "version = \"*\"");
        let error = declared_roots(&member, RENAMED_WORKSPACE, &pkgs).unwrap_err();
        assert!(
            matches!(&error, tessera_core::Error::DecoderResolution { package, .. } if package == "csv")
        );
        assert_eq!(
            error.failure_class(),
            tessera_core::error::FailureClass::RuleRefusal
        );
    }

    #[test]
    fn invalid_or_unmatched_manifest_versions_and_invalid_locked_versions_refuse() {
        let pkgs = lock_fixture();
        for replacement in ["version = 'invalid'", "version = 1", "version = '4'"] {
            let workspace = DECLARED_WORKSPACE.replace("version = \"1\"", replacement);
            assert!(matches!(declared_roots(DECLARED_MEMBER, &workspace, &pkgs),
                Err(tessera_core::Error::DecoderResolution { package, .. }) if package == "csv"));
        }
        let mut broken = pkgs;
        let owner = broken.iter_mut().find(|p| p.name == "reader").unwrap();
        owner.deps[0].version = Some("invalid".into());
        broken
            .iter_mut()
            .find(|p| p.source.as_deref() == Some(DEFAULT_REGISTRY))
            .unwrap()
            .version = "invalid".into();
        assert!(
            matches!(declared_roots(DECLARED_MEMBER, DECLARED_WORKSPACE, &broken),
            Err(tessera_core::Error::DecoderResolution { package, .. }) if package == "csv")
        );
    }

    #[test]
    fn selector_keys_refuse_collisions_and_ambiguous_keys() {
        let pkgs = lock_fixture();
        let owner = resolve(&pkgs, "reader", None).unwrap();
        let candidates = resolved_closure(&pkgs, &[owner]).unwrap();
        let bridge = resolve(&pkgs, "bridge", None).unwrap();
        assert!(select_packages(&pkgs, &[("csv", bridge)], &candidates, "csv").is_err());
        assert!(select_packages(
            &pkgs,
            &[("input", owner), ("input", bridge)],
            &candidates,
            "input"
        )
        .is_err());
        assert!(select_packages(&pkgs, &[("input", owner)], &[], "input").is_err());
    }

    #[test]
    fn source_qualified_edges_preserve_duplicate_locked_identities() {
        let pkgs = lock_fixture();
        let owner = resolve(&pkgs, "reader", None).unwrap();
        let candidates = resolved_closure(&pkgs, &[owner]).unwrap();
        let copies: Vec<_> = candidates.iter().filter(|p| p.name == "csv").collect();
        assert_eq!(copies.len(), 2);
        assert_ne!(copies[0].source, copies[1].source);
        let ambiguous = Edge {
            name: "csv".into(),
            version: Some("1.4.0".into()),
            source: None,
        };
        assert!(resolve(&pkgs, "csv", Some("1.4.0")).is_err());
        assert!(matches!(resolve_edge(&pkgs, &ambiguous),
            Err(tessera_core::Error::DecoderResolution { package, .. }) if package == "csv"));
        let mut broken = pkgs.clone();
        broken.iter_mut().find(|p| p.name == "bridge").unwrap().deps[0].name = "missing".into();
        assert!(matches!(closure(&broken, &["reader".into()]),
            Err(tessera_core::Error::DecoderResolution { package, .. }) if package == "missing"));
    }

    #[test]
    fn selectors_follow_version_free_paths_across_dependency_bumps() {
        let mut pkgs = lock_fixture();
        for version in ["1.4.0", "2.0.0"] {
            for p in &mut pkgs {
                if p.name == "csv" {
                    p.version = version.into();
                }
                for edge in &mut p.deps {
                    if edge.name == "csv" {
                        edge.version = Some(version.into());
                    }
                }
            }
            let root = resolve(&pkgs, "reader", None).unwrap();
            let candidates = resolved_closure(&pkgs, &[root]).unwrap();
            let roots = [("input", root)];
            let selected = select_packages(&pkgs, &roots, &candidates, "input/bridge/csv").unwrap();
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0].version, version);
            assert_eq!(
                selected[0].source.as_deref(),
                Some("git+https://example.org/csv#abc")
            );
            assert_eq!(
                select_packages(&pkgs, &roots, &candidates, "csv")
                    .unwrap()
                    .len(),
                2
            );
            assert!(select_packages(&pkgs, &roots, &candidates, "csv@1.4.0").is_err());
            assert!(select_packages(&pkgs, &roots, &candidates, "input/unknown").is_err());
            let keyed = [("input".into(), root)];
            const ALL: &[&str] = &["reader", "bridge", "input/bridge/csv", "input/csv"];
            for (executed, valid) in [
                (ALL, true),
                (&ALL[..3], false),
                (&["reader", "bridge", "csv", "input/bridge/csv"], false),
                (&["reader", "bridge", "csv", "unknown"], false),
            ] {
                let declaration = LaneClassification {
                    lane: "fixture",
                    executed,
                    excluded: &[],
                };
                assert_eq!(classified(&pkgs, &keyed, &declaration).is_ok(), valid);
            }
        }
    }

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
