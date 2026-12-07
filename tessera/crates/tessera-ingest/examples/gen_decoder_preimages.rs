//! Regenerate `tests/fixtures/decoder-preimages.txt` from the locked lane declarations.
//!
//! Run from the workspace: `cargo run -p tessera-ingest --example gen_decoder_preimages`.
//! Updating these identity goldens is a reviewed decoder event, alongside the ingest corpus.

use tessera_ingest::decode_path::{declared_lane_roots, lane_preimage, parse_lock, LANES};

fn main() {
    let member = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let workspace = member.parent().unwrap().join("../../Cargo.toml");
    let lock = workspace.with_file_name("Cargo.lock");
    let pkgs = parse_lock(&std::fs::read_to_string(lock).expect("workspace Cargo.lock"));
    let roots = declared_lane_roots(
        &std::fs::read_to_string(&member).expect("member Cargo.toml"),
        &std::fs::read_to_string(&workspace).expect("workspace Cargo.toml"),
        &member,
        &workspace,
        &pkgs,
    )
    .expect("declared lane roots");
    for (lane, roots) in roots {
        let declaration = LANES
            .iter()
            .find(|d| d.lane == lane)
            .expect("lane declaration");
        let preimage = lane_preimage(&pkgs, &roots, declaration).expect("classified decode path");
        println!("{lane}\t{preimage}");
    }
}
