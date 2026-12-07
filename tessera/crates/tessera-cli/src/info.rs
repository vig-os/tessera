//! `tessera info` — what *this* build is (ADR-0057 §7).
//!
//! Feature selection may decide whether a format is **readable**; it may never change the **bytes**
//! produced for a readable one (ADR-0057 §7's guarantee, enforced by §5's gates). That makes the
//! feature set of a binary a support question rather than a correctness one — but only if someone
//! who did not build the binary can *see* it. Before this, `--version` printed a bare version and
//! every "why did this fail?" cost a round-trip.
//!
//! Three lines, one question each:
//!
//! ```text
//! tessera 0.1.0-alpha.1  (format tessera_version 0.0.0)
//! backends:   blob · dicom 0.9.7 · dicom-series 0.9.7 · hdf-compound 1.14.6 · nifti · raw
//! disabled:   (none)
//! build:      static-hdf5=no · cloud=no · sql=no
//! ```
//!
//! `--json` emits the same facts in a shape meant to be embedded in `aux/provenance.json`.
//!
//! **The flavor is deliberately NOT sealed.** ADR-0056 §6a seals the `ingest_decoder` triple — the
//! decoder name, its `=`-pinned version, and a digest over the resolved decode-relevant features: the
//! things that actually determined the bytes. A compile-time bundle label did not, and sealing it
//! would invite the false inference "same flavor ⇒ same bytes". ADR-0042's line holds: sealed = what
//! changed the bytes; `aux/` = who was in the room.
//!
//! What the `--json` form *does* add is the **pre-image** of that sealed feature digest. Without it
//! the digest would be a label nobody could check; with it, anyone holding a `.tsra` and a matching
//! `tessera info --json` can verify the correspondence.

use std::io::Write;

use serde::Serialize;
use tessera_core::{Error, Result};
use tessera_ingest::backends::{backend_version, backends_disabled, BACKENDS_ENABLED};

/// A **build mode** — how this binary was assembled, as opposed to what it can decode.
///
/// ADR-0057 §4/§5 keeps these separate on purpose: `static-hdf5` is not a capability (it only
/// switches how libhdf5 links) and is deliberately excluded from the `full` capability set, while
/// `cloud` and `sql` add surfaces rather than decoders. All three are `cfg!`, so they cost nothing
/// at runtime and cannot disagree with the binary they were compiled into.
const BUILD_FLAGS: &[(&str, bool)] = &[
    ("static-hdf5", cfg!(feature = "static-hdf5")),
    ("cloud", cfg!(feature = "cloud")),
    ("sql", cfg!(feature = "sql")),
];

/// One compiled-in backend and, when there is one to report, its decoder version.
#[derive(Debug, Serialize)]
struct BackendInfo {
    name: &'static str,
    /// Omitted for the in-tree parsers, which have no third-party decoder to name.
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
}

/// The machine-readable form of `tessera info`, shaped for `aux/provenance.json`.
#[derive(Debug, Serialize)]
struct Info {
    /// The software version (ADR-0052 §1) — `CARGO_PKG_VERSION`, not the format version.
    tessera_version: &'static str,
    /// The format/spec version this build *writes* into a manifest's `tessera_version` field.
    format_version: &'static str,
    backends: Vec<BackendInfo>,
    /// Known backend names whose handler is not in this build. Non-empty as soon as a generic-ingest
    /// lane is switched off (ADR-0057 §5) — which is what makes the two error classes (exit 3 "not
    /// compiled in" vs exit 2 "unknown name") distinguishable to a script.
    backends_disabled: Vec<&'static str>,
    /// Build modes, by the same names their Cargo features carry.
    build: std::collections::BTreeMap<&'static str, bool>,
    /// The **pre-image** of the `ingest_decoder` feature digest that this build seals into every
    /// generic-ingest product's recipe (ADR-0056 §6a).
    ///
    /// The sealed triple carries `blake3(<this string>)`. Printing the pre-image here is what keeps
    /// that digest from being a one-way function with no inverse anywhere: a reader holding a `.tsra`
    /// and a `tessera info --json` from the same version can confirm the digest rather than merely
    /// observe it. Unsealed by design — it is a diagnostic about the build, and ADR-0042's line is
    /// that `aux/` holds who was in the room.
    /// Absent on a build with no workspace lockfile (see `tessera_ingest::decoder`): a digest over an
    /// empty pre-image would be identical for every such build, so absence is the honest record.
    ///
    /// **One entry per ingest lane** (#477). It was a single string until the digest went per-lane, and
    /// that was the defect: a parquet product committed to the crate list of every other lane, so adding
    /// `zip` for `.npz` moved the `manifest_hash` of every parquet and csv product in the corpus.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    ingest_decode: std::collections::BTreeMap<&'static str, DecodeLaneInfo>,
}

/// One lane's decoder digest and the pre-image it is taken over.
#[derive(Debug, serde::Serialize)]
struct DecodeLaneInfo {
    /// The sealed `blake3:…` third component of that lane's `ingest_decoder` triple.
    ///
    /// Absent for an **in-tree** lane (see `in_tree`), which has no third-party decode path to digest.
    #[serde(skip_serializing_if = "Option::is_none")]
    digest: Option<String>,
    /// The exact string it is a digest of, so the correspondence is checkable rather than asserted. This
    /// is what keeps the sealed digest from being a one-way label with no inverse anywhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    features: Option<&'static str>,
    /// This lane's decoder is **our own code**, with no third-party crate on its path — so there is
    /// nothing to pin and no digest to take (`.npy`: ADR-0056 §12 declined `ndarray-npy` because "NPY is
    /// a header parse plus a memcpy").
    ///
    /// Reported rather than omitted. Dropping the lane would be the more convenient shape, but it would
    /// make a build that *has* the lane indistinguishable from one compiled without it — the seal says
    /// `tessera/npy` read the bytes, and `info` has to be able to corroborate that.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    in_tree: bool,
}

fn collect(version: impl Fn(&str) -> Result<Option<String>>) -> Result<Info> {
    Ok(Info {
        tessera_version: env!("CARGO_PKG_VERSION"),
        format_version: tessera_core::manifest::TESSERA_VERSION,
        backends: BACKENDS_ENABLED
            .iter()
            .map(|&name| {
                Ok(BackendInfo {
                    name,
                    version: version(name)?,
                })
            })
            .collect::<Result<_>>()?,
        backends_disabled: backends_disabled(),
        build: BUILD_FLAGS.iter().copied().collect(),
        ingest_decode: tessera_ingest::decoder::ALL
            .iter()
            .map(|d| {
                // Both or neither: a digest whose pre-image we cannot print would be exactly the
                // unfalsifiable label §6a rejected. Neither is the honest record for an in-tree lane,
                // which is reported with `in_tree` instead of being dropped.
                Ok(match (d.feature_preimage()?, d.feature_digest()?) {
                    (Some(p), Some(dg)) => (
                        d.name,
                        DecodeLaneInfo {
                            digest: Some(dg),
                            features: Some(p),
                            in_tree: false,
                        },
                    ),
                    _ => (
                        d.name,
                        DecodeLaneInfo {
                            digest: None,
                            features: None,
                            in_tree: true,
                        },
                    ),
                })
            })
            .collect::<Result<_>>()?,
    })
}

/// Render `name version` / `name` for the human `backends:` line.
fn render(b: &BackendInfo) -> String {
    match &b.version {
        Some(v) => format!("{} {v}", b.name),
        None => b.name.to_string(),
    }
}

/// `tessera info [--json]` — the version, the resolved backend set, and the build-mode flags.
pub fn info(json: bool, out: &mut dyn Write) -> Result<()> {
    write_info(json, out, collect(backend_version))
}

fn write_info(json: bool, out: &mut dyn Write, collected: Result<Info>) -> Result<()> {
    let i = collected?;
    if json {
        let text = serde_json::to_string_pretty(&i)
            .map_err(|e| Error::Invalid(format!("info: serialize: {e}")))?;
        return writeln!(out, "{text}").map_err(Error::from);
    }

    writeln!(
        out,
        "tessera {}  (format tessera_version {})",
        i.tessera_version, i.format_version
    )
    .map_err(Error::from)?;
    let backends: Vec<String> = i.backends.iter().map(render).collect();
    writeln!(out, "backends:   {}", backends.join(" · ")).map_err(Error::from)?;
    let disabled = if i.backends_disabled.is_empty() {
        "(none)".to_string()
    } else {
        i.backends_disabled.join(" · ")
    };
    writeln!(out, "disabled:   {disabled}").map_err(Error::from)?;
    // Declaration order here, not the map's sorted order: ADR-0057 §7 reads build mode first
    // (`static-hdf5=yes · cloud=yes · sql=no`). The JSON form keeps the map, whose sorted keys are
    // what the repo's JCS canonicalisation wants anyway.
    let flags: Vec<String> = BUILD_FLAGS
        .iter()
        .map(|(name, on)| format!("{name}={}", if *on { "yes" } else { "no" }))
        .collect();
    writeln!(out, "build:      {}", flags.join(" · ")).map_err(Error::from)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(all(feature = "dicom", feature = "hdf5"))]
    use tessera_ingest::backends::BACKENDS_ALL;

    fn human() -> String {
        let mut buf = Vec::new();
        info(false, &mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn human_form_reports_version_backends_and_build_modes() {
        let out = human();
        let mut lines = out.lines();

        let first = lines.next().unwrap();
        assert!(
            first.starts_with(&format!("tessera {} ", env!("CARGO_PKG_VERSION"))),
            "first line must lead with the software version: {first}"
        );
        assert!(
            first.contains(tessera_core::manifest::TESSERA_VERSION),
            "first line must name the format version too: {first}"
        );

        let backends = lines.next().unwrap();
        assert!(backends.starts_with("backends:   "));
        for name in BACKENDS_ENABLED {
            assert!(
                backends.contains(name),
                "compiled-in backend '{name}' missing from: {backends}"
            );
        }

        // A full build has every lane on, so nothing is disabled. Under
        // `--no-default-features` the same line must name them instead of the ingest failing with a
        // parse error — that is the whole point of the total-enum/gated-handler split (ADR-0057 §6).
        let disabled = lines.next().unwrap();
        if backends_disabled().is_empty() {
            assert_eq!(disabled, "disabled:   (none)");
        } else {
            for name in backends_disabled() {
                assert!(disabled.contains(name), "'{name}' missing from: {disabled}");
            }
        }

        let build = lines.next().unwrap();
        for (flag, _) in BUILD_FLAGS {
            assert!(
                build.contains(&format!("{flag}=")),
                "build mode '{flag}' missing from: {build}"
            );
        }
        assert!(lines.next().is_none(), "info is exactly four lines");
    }

    /// The build-mode line must describe *this* binary, not a hard-coded guess. The test binary is
    /// compiled with the same features as the crate under test, so `cfg!` is the ground truth to
    /// compare against.
    #[test]
    fn build_modes_track_the_compiled_features() {
        let out = human();
        let expect = |flag: &str, on: bool| {
            let want = format!("{flag}={}", if on { "yes" } else { "no" });
            assert!(out.contains(&want), "expected '{want}' in: {out}");
        };
        expect("static-hdf5", cfg!(feature = "static-hdf5"));
        expect("cloud", cfg!(feature = "cloud"));
        expect("sql", cfg!(feature = "sql"));
    }

    /// ADR-0056 §6a: the sealed feature digest must be *checkable*, not merely observable. So the
    /// JSON form carries both the digest and its pre-image, and they must correspond — otherwise the
    /// sealed third component of the triple would be a label with no inverse anywhere.
    #[test]
    fn the_sealed_feature_digest_is_invertible_from_this_output() {
        let mut buf = Vec::new();
        info(true, &mut buf).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&buf).unwrap();
        let lanes = v["ingest_decode"]
            .as_object()
            .expect("a workspace build emits one entry per lane");
        assert_eq!(
            lanes.len(),
            tessera_ingest::decoder::ALL.len(),
            "one entry per lane: {lanes:?}"
        );
        let mut in_tree = Vec::new();
        for (lane, e) in lanes {
            // An in-tree lane has no third-party decode path, so it carries neither a pre-image nor a
            // digest — and says which it is, rather than being absent. Asserted as an exclusive-or so
            // a lane cannot quietly report both, or a digest with no pre-image to check it against.
            if e.get("in_tree").and_then(|v| v.as_bool()) == Some(true) {
                assert!(
                    e.get("features").is_none() && e.get("digest").is_none(),
                    "lane {lane}: an in-tree lane must carry no pre-image and no digest: {e:?}"
                );
                in_tree.push(lane.as_str());
                continue;
            }
            let preimage = e["features"].as_str().expect("the pre-image");
            let digest = e["digest"].as_str().expect("…and its digest");
            assert_eq!(
                digest,
                tessera_core::hash::digest(preimage.as_bytes()),
                "lane {lane}: the printed digest must be blake3 of the printed pre-image"
            );
        }
        // Bounded, not blanket: exactly the NumPy `.npy` lane is in-tree. A second digest-less lane
        // would be indistinguishable from the first in the seal, so it has to fail here.
        assert_eq!(
            in_tree,
            vec!["tessera/npy"],
            "exactly one lane is in-tree: {lanes:?}"
        );
        // Distinct per lane — before #477 every lane printed, and sealed, the same digest.
        let digests: std::collections::BTreeSet<&str> = lanes
            .values()
            .filter_map(|e| e["digest"].as_str())
            .collect();
        assert_eq!(
            digests.len(),
            lanes.len() - in_tree.len(),
            "each lane with a decode path has its own digest"
        );

        let preimage = lanes["arrow-rs/parquet"]["features"].as_str().unwrap();
        let digest = lanes["arrow-rs/parquet"]["digest"].as_str().unwrap();
        let sealed = tessera_ingest::decoder::Decoder::PARQUET
            .to_value()
            .unwrap();
        assert_eq!(sealed["features"].as_str().unwrap(), digest);
        // The pre-image names the DECODER PINS and nothing else. An earlier derivation also named this
        // build's feature selection and this crate's version; both were removed because both made
        // `manifest_hash` move when the interpretation of the file did not (see
        // `tessera-ingest/build.rs`). Asserting the absence here keeps `tessera info` honest about what
        // the sealed digest actually covers.
        assert!(
            preimage.starts_with("v2;pins="),
            "the pre-image declares its derivation version, then the decoder pins: {preimage}"
        );
        // And it names this lane's whole decode path, not just the reader: the Thrift metadata parser and
        // the page codecs were absent until #477, so a swapped decompressor moved nothing.
        for want in ["thrift=", "snap=", "flatbuffers=", "crc32fast="] {
            assert!(
                preimage.contains(want),
                "the parquet lane pins {want}: {preimage}"
            );
        }
        assert!(
            !preimage.contains("features="),
            "a lane that was not compiled in did not read the file: {preimage}"
        );
    }

    #[test]
    fn json_form_is_parseable_and_carries_the_same_facts() {
        let mut buf = Vec::new();
        info(true, &mut buf).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&buf).unwrap();

        assert_eq!(v["tessera_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(v["format_version"], tessera_core::manifest::TESSERA_VERSION);
        assert_eq!(
            v["backends"].as_array().unwrap().len(),
            BACKENDS_ENABLED.len()
        );
        assert_eq!(
            v["backends_disabled"].as_array().unwrap().len(),
            backends_disabled().len()
        );
        assert_eq!(v["build"]["cloud"], cfg!(feature = "cloud"));

        // hdf-compound reports the libhdf5 actually linked; the in-tree parsers report no decoder.
        let by_name = |n: &str| {
            v["backends"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["name"] == n)
                .cloned()
        };
        if let Some(hdf) = by_name("hdf-compound") {
            assert!(hdf["version"].is_string());
        } else {
            assert!(backends_disabled().contains(&"hdf-compound"));
            assert!(tessera_ingest::backends::backend_version("hdf-compound")
                .unwrap()
                .is_none());
        }
        assert!(by_name("raw").unwrap().get("version").is_none());
    }

    #[test]
    fn resolution_refusal_reaches_both_info_formats() {
        for json in [false, true] {
            let mut out = Vec::new();
            let refusal = collect(|_| {
                tessera_ingest::decode_path::resolve(&[], "missing", None).map(|_| None)
            });
            assert!(matches!(write_info(json, &mut out, refusal),
                Err(Error::DecoderResolution { package, .. }) if package == "missing"));
            assert!(out.is_empty());
        }
    }

    /// A full build carries every vendor reader and every default generic lane.
    #[cfg(all(feature = "dicom", feature = "hdf5"))]
    #[test]
    fn full_build_compiles_every_known_backend() {
        assert_eq!(BACKENDS_ENABLED, BACKENDS_ALL);
        assert!(human().contains("disabled:   (none)"));
    }
}
