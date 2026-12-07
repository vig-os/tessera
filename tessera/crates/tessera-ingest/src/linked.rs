//! The dependency resolution this crate was **compiled against** — the source of every decoder version
//! and every decode-path pin that [`crate::decoder`] seals and `tessera info` prints (ADR-0056 §6a, #979).
//!
//! # Why this is read by the compiler, not by `build.rs`
//!
//! Until #979 `build.rs` read the workspace `Cargo.lock` and re-emitted the pins as `rustc-env` values.
//! That gave the right answer only when the build script happened to re-run, and cargo cannot know when it
//! must: it never keys a build-script **run** on the package's normal dependencies (only on the script's
//! own build-dependencies and on `links` dependencies), and it leaves a workspace member's path out of the
//! unit hash. So two checkouts sharing one `CARGO_TARGET_DIR` share one run, the second reuses the first's
//! output, and a binary linking parquet `58.4.1` sealed `=58.4.2`. Any `rerun-if-changed` trigger is
//! mtime-based and cannot tell two checkouts apart, so no trigger fixes that.
//!
//! The **library** compile unit is the one cargo does key on what is linked: its unit hash covers the
//! version, source and resolved features of every crate in its dependency graph, so a different decoder is
//! a different unit and is compiled afresh. This module therefore takes the lockfile with `include_str!`
//! *in that unit*, with the path built from this compile's own `CARGO_MANIFEST_DIR` — the checkout being
//! compiled, never one remembered from an earlier run. The lockfile is the resolution cargo is building
//! this unit from, so every version of a linked crate read out of it is the version linked. No option
//! that reads the linked crates themselves exists for most of them: of the lane roots, only parquet
//! exports its version (`DEFAULT_CREATED_BY`), and `tests/linked_decoder_identity.rs` holds the two to
//! each other.
//!
//! # Limits, stated
//!
//! - **The candidate set is wider than what is linked.** A lane's pins are the lockfile closure of its
//!   root crates (see [`crate::decode_path`]), which can include a crate this build does not link — one
//!   reached only on another target, or only under a feature no crate in this build enables. For such a
//!   crate the pin is what the lockfile said when this unit was compiled. It can go stale only when two
//!   checkouts lock identical linked graphs and differ in that unlinked crate alone, and then the pin
//!   describes code that did not run in either binary.
//! - **This crate's own sources are still told apart by mtime.** The lane definitions (`Cargo.toml`
//!   `[features]`) and the digest membership (`decode_path.rs`) are this crate's source, and cargo checks
//!   a path package's sources by mtime, so two checkouts sharing a target dir that link identical graphs
//!   and differ only in those files can reuse each other's library unit. That is cargo's limit for every
//!   line of every workspace crate, not something specific to the seal, and it is why each agent gets its
//!   own target slot.
//! - **Built as a git or path dependency of another workspace, the lockfile read is ours, not theirs.**
//!   `../../Cargo.lock` is then this repository's lockfile, while cargo resolved the consumer's, so a
//!   pin can name a version the consumer did not link. Unchanged by #979 (the build script read the same
//!   file); tracked in #989.
//! - **Size.** The lockfile (~210 KiB) and this crate's `Cargo.toml` are embedded in every binary that
//!   links this crate, and parsed once, on first use.
//! - **No workspace, no record.** Built as a packaged crate (crates.io, `cargo package`), there is no
//!   workspace lockfile next to the manifest; `build.rs` then leaves the `tessera_workspace_lock` cfg off,
//!   every lookup here is `None`, and the sealed triple carries only the decoder's name — absent rather
//!   than guessed. Before #979 the build script also found a packaged crate's bundled `Cargo.lock`
//!   by walking up from its manifest, so packaged builds did seal versions. The crate is not published.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::decode_path::{
    declared_lane_roots, lane_preimage, parse_lock, refusal, resolve, Pkg, LANES,
};
use tessera_core::Result;

/// The workspace lockfile and this crate's manifest, as compiled into this unit.
#[cfg(tessera_workspace_lock)]
const SOURCES: Option<(&str, &str, &str)> = Some((
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml")),
));
#[cfg(not(tessera_workspace_lock))]
const SOURCES: Option<(&str, &str, &str)> = None;

/// The parsed resolution: every locked package, and each lane's pre-image.
struct Resolution {
    pkgs: Vec<Pkg>,
    preimages: BTreeMap<String, String>,
    versions: BTreeMap<String, String>,
}

static RESOLUTION: OnceLock<Resolution> = OnceLock::new();

fn build_resolution(lock: &str, member: &str, workspace: &str) -> Result<Resolution> {
    let pkgs = parse_lock(lock);
    let roots = declared_lane_roots(
        member,
        workspace,
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")),
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml")),
        &pkgs,
    )?;
    let mut preimages = BTreeMap::new();
    let mut versions = BTreeMap::new();
    for (lane, roots) in roots {
        let declaration = LANES
            .iter()
            .find(|d| d.lane == lane)
            .ok_or_else(|| refusal(&lane, "missing lane classification"))?;
        for (key, p) in &roots {
            versions.insert(key.clone(), p.version.clone());
        }
        preimages.insert(lane, lane_preimage(&pkgs, &roots, declaration)?);
    }
    Ok(Resolution {
        pkgs,
        preimages,
        versions,
    })
}

/// Cache successful resolutions only, propagating refusals without losing their package identity.
fn resolution() -> Result<Option<&'static Resolution>> {
    let Some((lock, member, workspace)) = SOURCES else {
        return Ok(None);
    };
    if let Some(r) = RESOLUTION.get() {
        return Ok(Some(r));
    }
    let r = build_resolution(lock, member, workspace)?;
    Ok(Some(RESOLUTION.get_or_init(|| r)))
}

/// The version of a declared lane dependency key, or a uniquely named locked package for other backends.
/// Missing or ambiguous identities refuse; only a build without a workspace lockfile returns `None`.
pub(crate) fn version_of(key: &str) -> Result<Option<&'static str>> {
    let Some(r) = resolution()? else {
        return Ok(None);
    };
    if let Some(version) = r.versions.get(key) {
        return Ok(Some(version));
    }
    Ok(Some(resolve(&r.pkgs, key, None)?.version.as_str()))
}

/// The compiled lane pre-image; unknown lanes refuse instead of silently omitting the digest.
pub(crate) fn preimage_of(lane: &str) -> Result<Option<&'static str>> {
    let Some(r) = resolution()? else {
        return Ok(None);
    };
    r.preimages
        .get(lane)
        .map(|p| Some(p.as_str()))
        .ok_or_else(|| refusal(lane, "no resolved lane pre-image"))
}

#[cfg(all(test, tessera_workspace_lock))]
mod tests {
    use super::*;
    #[test]
    fn compiled_resolution_honors_declared_only_roots() {
        let (lock, member, workspace) = SOURCES.unwrap();
        let declared = member.replace(r#"csv = ["dep:csv"]"#, "csv = []")
            + "\n[package.metadata.tessera.decode-roots]\ncsv = [\"csv\"]\n";
        let declared = build_resolution(lock, &declared, workspace).unwrap();
        let expected = build_resolution(lock, member, workspace).unwrap();
        assert_eq!(declared.preimages, expected.preimages);
    }
}
