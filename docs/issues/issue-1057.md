---
type: issue
state: open
created: 2026-11-30T21:40:49Z
updated: 2026-11-30T21:40:49Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1057
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:24.785Z
---

# [Issue 1057]: [deps: migrate age and the dalek graph to curve25519-dalek >=5.1.0](https://github.com/vig-os/tessera/issues/1057)

Track removal of the scoped RUSTSEC-2026-0620 ignore introduced for #1056.

## Blocking dependency

Published age 0.12.1 and 0.11.5 require curve25519-dalek ^4 and x25519-dalek ^2. ed25519-dalek 3.0.0 and x25519-dalek 3.0.0 accept curve25519-dalek ^5.0.0 (therefore patched 5.1.0); ssh-key 0.7.0-rc.12 accepts ed25519-dalek ^3, but age has no compatible release. Published constraints were checked through the crates.io dependencies API on 2026-11-30.

Upstream age migration request: https://github.com/str4d/rage/issues/657
Advisory and backend details: https://github.com/dalek-cryptography/curve25519-dalek/issues/934

## Current exposure proof

The locked version is curve25519-dalek 4.1.3. Its build.rs emits cfg(nightly) only for rustc_version::Channel::Nightly; src/backend/vector/mod.rs gates the vulnerable ifma module on cfg(nightly). Its x86_64 default is simd (AVX2 on stable); aarch64 and wasm use serial.

- tessera/rust-toolchain.toml selects stable; the current Nix dev shell reports rustc 1.96.0.
- flake.nix overrides crane with that toolchain, covering Nix binaries, the Python extension used to assemble the wheel, and both wasm checks.
- cargo-dist builds the nested tessera workspace with its stable toolchain file; dist-workspace.toml and release.yml supply no nightly override. macos-build.yml uses the same dist build, and builds the Python cdylib in tessera/.
- Repository-wide inspection found no RUSTFLAGS/rustflags, cfg(nightly), backend override, or target-feature override enabling this code. The local target RUSTFLAGS only selects the mold linker.
- Baseline cargo deny check advisories on dev 2b20d65823f74b619e7d07776d7dcf6cbc9b8a3e exits 1 for this advisory.

## Exit criteria

When age ships compatible constraints, upgrade the entire graph to curve25519-dalek >=5.1.0, including ed25519-dalek, x25519-dalek and ssh-key as needed. Remove the ignore, regenerate feature snapshots, verify existing signature vectors and sealed corpus bytes, and run signature and share/open round-trip tests plus the advisory gate. Reassess the ignore before any toolchain/backend change; enabling nightly invalidates this proof.

