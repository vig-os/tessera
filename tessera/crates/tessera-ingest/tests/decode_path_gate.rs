//! The gate behind the per-lane decoder digest (ADR-0056 §6a, #477): **every candidate on a lane's decode
//! path must be classified**, either into the digest or out of it with a reason.
//!
//! This is the part of #477 that is worth more than either list. Before it, the decode-path crate list was
//! hand-maintained and additive, so forgetting a crate silently narrowed what the sealed digest claimed —
//! and three crates' worth of that had accumulated unnoticed: the Thrift reader that parses Parquet's
//! metadata, the FlatBuffers reader that parses Arrow IPC's, and every page codec. A digest that omits the
//! decompressor cannot answer the question it exists for.
//!
//! So the direction is inverted. The candidate set is *derived* from the lockfile, and an unclassified
//! candidate **fails this test**. A new decode-path dependency therefore stops the build until someone
//! decides whether it can change a decoded value — which is the moment that judgement is cheapest and
//! best-informed. Over-claiming is loud (visible churn); under-claiming used to be silent.
//!
//! Deliberately reads `Cargo.lock` rather than shelling out to `cargo metadata`: it needs no subprocess,
//! no network and no registry, so it has the same teeth in the hermetic flake check as it does locally. A
//! gate that silently degrades to vacuous in CI is worse than no gate.

use std::collections::{BTreeMap, BTreeSet};

use tessera_ingest::decode_path::{
    classification, classified, declared_lane_roots, lane_preimage, lane_roots, parse_lock,
    resolved_closure, Classification, LaneClassification, Pkg, LANES, PREIMAGE_VERSION,
};

fn fixture_preimage(lock: &str, executed: &'static [&'static str]) -> String {
    let pkgs = parse_lock(lock);
    let declaration = LaneClassification {
        lane: "fixture",
        executed,
        excluded: &[],
    };
    lane_preimage(&pkgs, &[("input".into(), &pkgs[0])], &declaration).unwrap()
}

fn workspace_files() -> (String, String) {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cargo_toml =
        std::fs::read_to_string(manifest_dir.join("Cargo.toml")).expect("our Cargo.toml");
    // The workspace lockfile: crates/tessera-ingest → crates → <workspace root>.
    let lock = manifest_dir
        .ancestors()
        .map(|d| d.join("Cargo.lock"))
        .find(|p| p.is_file())
        .and_then(|p| std::fs::read_to_string(p).ok())
        .expect("a workspace build has a lockfile");
    (cargo_toml, lock)
}

struct GateResolution {
    candidates: Vec<(String, Pkg, Option<Classification>)>,
    preimages: BTreeMap<String, String>,
}

fn resolution(member: &str, lock: &str) -> GateResolution {
    let pkgs = parse_lock(lock);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = std::fs::read_to_string(dir.join("../../Cargo.toml")).unwrap();
    let lanes = declared_lane_roots(
        member,
        &workspace,
        &dir.join("Cargo.toml"),
        &dir.join("../../Cargo.toml"),
        &pkgs,
    )
    .unwrap();
    let mut out = GateResolution {
        candidates: Vec::new(),
        preimages: BTreeMap::new(),
    };
    for (lane, roots) in lanes {
        let declaration = LANES.iter().find(|d| d.lane == lane).unwrap();
        let decisions = classified(&pkgs, &roots, declaration).unwrap();
        out.preimages.insert(
            lane.clone(),
            lane_preimage(&pkgs, &roots, declaration).unwrap(),
        );
        for p in
            resolved_closure(&pkgs, &roots.iter().map(|(_, p)| *p).collect::<Vec<_>>()).unwrap()
        {
            let decision = decisions.iter().find(|(pkg, _)| *pkg == p).map(|(_, d)| *d);
            out.candidates.push((lane.clone(), p.clone(), decision));
        }
    }
    out
}

/// Every crate reachable on a lane's decode path is either in the digest or excluded with a reason.
///
/// The failing message is written to be actionable, because the person who trips this is mid-way through
/// adding a dependency and needs to know what the decision is, not merely that there is one.
#[test]
fn every_decode_path_candidate_is_classified() {
    let (cargo_toml, lock) = workspace_files();
    let candidates = resolution(&cargo_toml, &lock).candidates;
    assert!(!candidates.is_empty(), "no candidates derived");

    let mut unclassified: BTreeSet<String> = BTreeSet::new();
    for (lane, p, decision) in &candidates {
        if decision.is_none() {
            unclassified.insert(format!("  lane {lane}: {} {}", p.name, p.version));
        }
    }
    assert!(
        unclassified.is_empty(),
        "unclassified crate(s) on an ingest decode path — each must go into the lane's executed list (it can change a \
         decoded value) or into the lane's exclusions with the reason it cannot, in crates/tessera-ingest/src/\
         decode_path.rs:\n{}",
        unclassified.into_iter().collect::<Vec<_>>().join("\n")
    );
}

/// Every declaration must resolve on its own lane, exactly once, with a nonempty reason.
#[test]
fn lane_declarations_are_reachable_unique_and_have_exclusion_reasons() {
    let (cargo_toml, lock) = workspace_files();
    let candidates = resolution(&cargo_toml, &lock).candidates;
    assert_eq!(
        LANES.len(),
        resolution(&cargo_toml, &lock).preimages.len(),
        "lane classification declaration count differs from Cargo capability lane count"
    );
    for declaration in LANES {
        let reachable: BTreeSet<&Pkg> = candidates
            .iter()
            .filter(|(lane, _, _)| lane == declaration.lane)
            .map(|(_, p, _)| p)
            .collect();
        let mut seen = BTreeSet::new();
        for (_, candidate, decision) in candidates
            .iter()
            .filter(|(lane, _, _)| lane == declaration.lane)
        {
            let name = &candidate.name;
            assert!(
                reachable.contains(candidate),
                "{}: stale {name}",
                declaration.lane
            );
            assert!(
                seen.insert(candidate),
                "{}: conflicting {name}",
                declaration.lane
            );
            assert!(
                decision.is_some_and(|decision| match decision {
                    Classification::Executed => true,
                    Classification::Excluded(reason) => !reason.is_empty(),
                }),
                "{}: missing reason for {name}",
                declaration.lane
            );
        }
    }
}

/// A crate resolving at **two versions** on one decode path must contribute **two pins**.
///
/// The bug this guards is the one that reached review (#477): the lockfile was scanned by NAME, so
/// `base64` — present at 0.21.7 and 0.22.1, with `parquet` depending on 0.22.1 — sealed 0.21.7, and a real
/// parquet `base64` bump would not have moved the digest. That is the same false sameness #477 exists to
/// remove, reproduced inside its own fix.
#[test]
fn a_crate_at_two_versions_contributes_two_pins() {
    let (cargo_toml, lock) = workspace_files();
    let data = resolution(&cargo_toml, &lock);
    for (lane, preimage) in data.preimages {
        let mut versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (_, p, decision) in data.candidates.iter().filter(|(l, _, _)| l == &lane) {
            if *decision == Some(Classification::Executed) {
                versions
                    .entry(p.name.clone())
                    .or_default()
                    .insert(p.version.clone());
            }
        }
        for (name, vs) in versions {
            for v in &vs {
                assert!(
                    preimage.contains(&format!("{name}={v}")),
                    "lane {lane}: {name} resolves at {v} on this path but the pre-image does not pin it \
                     ({} version(s) resolved): {preimage}",
                    vs.len()
                );
            }
        }
    }
    // And the property in the abstract, so it holds regardless of what this workspace happens to resolve.
    const TWO: &str = r#"
[[package]]
name = "csv"
version = "1.4.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = [
 "base64 0.21.7",
 "base64 0.22.1",
]

[[package]]
name = "base64"
version = "0.21.7"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "base64"
version = "0.22.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
    let p = fixture_preimage(TWO, &["csv", "base64"]);
    assert!(p.contains("base64=0.21.7"), "{p}");
    assert!(p.contains("base64=0.22.1"), "both versions are pinned: {p}");
}

/// No in-digest package may be a **path** dependency.
///
/// `Cargo.lock` records no path for one, so its pin would be `name=version@path` — an identity that cannot
/// distinguish two checkouts of the same version at different paths. Rather than pretend otherwise, the gate
/// refuses the situation, so the first decode-path crate vendored by path forces a deliberate decision.
#[test]
fn no_in_digest_package_is_a_path_dependency() {
    let (cargo_toml, lock) = workspace_files();
    let offenders: Vec<String> = resolution(&cargo_toml, &lock)
        .candidates
        .into_iter()
        .filter(|(_, p, decision)| {
            *decision == Some(Classification::Executed) && p.source.is_none()
        })
        .map(|(lane, p, _)| format!("  lane {lane}: {} {}", p.name, p.version))
        .collect();
    assert!(
        offenders.is_empty(),
        "in-digest path dependency/ies — the lockfile records no path, so the pin cannot identify which \
         checkout was used. Decide how to pin it before relying on the digest:\n{}",
        offenders.join("\n")
    );
}

/// The lanes are read from `[features]`, not restated, so this pins what that derivation currently yields —
/// including the exact root crates, which a single-line array scan silently truncated.
#[test]
fn the_lanes_are_derived_from_the_capability_features() {
    let (cargo_toml, _) = workspace_files();
    let lanes = lane_roots(&cargo_toml);
    let names: Vec<&str> = lanes.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(
        names,
        // `npz` is a lane; `npy` deliberately is NOT — it enables no `dep:`, because the `.npy`
        // parser is in-tree, so there is no third-party decode path for it to have (ADR-0056 #386
        // amendment). That asymmetry is the point of the split, so it is asserted rather than assumed.
        vec!["arrow", "csv", "npz", "parquet"],
        "the derived lane set changed — if a capability feature was added or renamed, the decoder \
         constants in `decoder.rs` need a matching `lane`"
    );
    let roots: BTreeMap<&str, Vec<&str>> = lanes
        .iter()
        .map(|(l, r)| (l.as_str(), r.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        roots["arrow"],
        vec!["arrow-array", "arrow-buffer", "arrow-ipc", "arrow-schema"]
    );
    assert_eq!(roots["csv"], vec!["csv"]);
    // `parquet` implies `arrow`, so its roots are arrow's plus the Parquet reader.
    assert_eq!(
        roots["parquet"],
        vec![
            "arrow-array",
            "arrow-buffer",
            "arrow-ipc",
            "arrow-schema",
            "parquet"
        ]
    );
    // `default` forwards to all three, and `static-hdf5` only forwards `hdf5-metno/…`, so neither is a
    // lane. Treating `default` as one would rebuild exactly the global list #477 removed.
    assert!(!names.contains(&"default"));
    assert!(!names.contains(&"static-hdf5"));
    assert!(!names.contains(&"full"));
    assert!(!names.contains(&"dicom"));
    assert!(!names.contains(&"hdf5"));
}

/// Each lane's pre-image is distinct, version-prefixed, and sorted — the three properties the seal rests
/// on. Sorted matters: an unsorted pre-image would depend on iteration order, so the same build could seal
/// two different digests.
#[test]
fn every_lane_preimage_is_versioned_distinct_and_sorted() {
    let (cargo_toml, lock) = workspace_files();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (lane, p) in resolution(&cargo_toml, &lock).preimages {
        let body = p
            .strip_prefix(&format!("{PREIMAGE_VERSION};pins="))
            .unwrap_or_else(|| {
                panic!("lane {lane} pre-image is not {PREIMAGE_VERSION}-prefixed: {p}")
            });
        // Sorted by (name, version), which is the identity — not by name alone.
        let keys: Vec<(&str, &str)> = body
            .split(',')
            .map(|e| {
                let (n, rest) = e.split_once('=').expect("name=version");
                (n, rest.split('@').next().unwrap_or(rest))
            })
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted, "lane {lane} pre-image is not sorted: {p}");
        assert!(seen.insert(p.clone()), "two lanes share a pre-image: {p}");
    }
}

/// A fork is a different pin from the registry release at the same version, and a **private registry** is
/// too — otherwise a company-internal fork published at 58.3.0 reads as the crates.io release.
#[test]
fn source_distinguishes_a_fork_and_a_private_registry_at_the_same_version() {
    fn one(source: &str) -> String {
        let lock =
            format!("\n[[package]]\nname = \"csv\"\nversion = \"1.4.0\"\nsource = \"{source}\"\n");
        fixture_preimage(&lock, &["csv"])
    }
    let crates_io = one("registry+https://github.com/rust-lang/crates.io-index");
    let private = one("registry+https://internal.example/index");
    let fork = one("git+https://github.com/example/csv?rev=deadbeef#deadbeef");
    // The default registry keeps the bare shape, so adopting `source` moved nothing on existing builds.
    assert_eq!(crates_io, "v2;pins=csv=1.4.0");
    assert!(
        private.contains("@registry+https://internal.example/index"),
        "{private}"
    );
    assert!(fork.contains("@git+"), "{fork}");
    assert_eq!(
        BTreeSet::from([&crates_io, &private, &fork]).len(),
        3,
        "same version, three different decoders — none may hash alike"
    );
}

/// Frozen before the refactor: feature selection cannot change any existing v2 bytes.
#[test]
fn existing_lane_preimages_and_decoder_digests_match_goldens() {
    let (cargo_toml, lock) = workspace_files();
    let goldens = include_str!("fixtures/decoder-preimages.txt");
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("../../../corpus/ingest-corpus.json")).unwrap();
    for (lane, actual) in resolution(&cargo_toml, &lock).preimages {
        let expected = goldens
            .lines()
            .find_map(|line| {
                let (name, preimage) = line.split_once('\t')?;
                (name == lane).then_some(preimage)
            })
            .expect("existing lane golden");
        assert_eq!(actual, expected, "{lane}: pre-image moved");
        let digest = tessera_core::hash::digest(actual.as_bytes());
        let decoder_name = match lane.as_str() {
            "arrow" => "arrow-rs/arrow-ipc",
            "csv" => "rust-csv",
            "npz" => "tessera/npz",
            "parquet" => "arrow-rs/parquet",
            _ => panic!("new lane requires a golden: {lane}"),
        };
        let matching: Vec<_> = corpus["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["ingest_decoder"]["name"] == decoder_name)
            .collect();
        assert!(!matching.is_empty(), "{lane}: no corpus decoder goldens");
        for fixture in matching {
            assert_eq!(fixture["ingest_decoder"]["features"], digest, "{lane}");
        }
    }
}

/// A decision belongs only to its named lane; unknown candidates never inherit a bucket.
#[test]
fn classifications_are_lane_local_and_unknowns_are_unclassified() {
    assert_eq!(classification("csv", "zip"), None);
    assert_eq!(classification("npz", "zip"), Some(Classification::Executed));
    assert_eq!(classification("csv", "serde_json"), None);
    for lane in LANES {
        assert_eq!(classification(lane.lane, "new-decoder"), None);
    }
    assert_eq!(classification("new-lane", "csv"), None);
}
