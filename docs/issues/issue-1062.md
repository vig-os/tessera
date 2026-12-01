---
type: issue
state: open
created: 2026-12-01T00:54:23Z
updated: 2026-12-01T00:54:23Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1062
comments: 0
labels: bug, area:ci
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:23.632Z
---

# [Issue 1062]: [ci: guard that the RUSTSEC-2026-0620 ignore only holds on a stable toolchain](https://github.com/vig-os/tessera/issues/1062)

PR #1060 (#1056) ignores RUSTSEC-2026-0620 (curve25519-dalek 4.1.3, AVX-512 backend) in `tessera/deny.toml`. The ignore is justified because the vulnerable `ifma` backend compiles only under `cfg(nightly)`, which curve25519-dalek's build.rs sets only on a nightly compiler, and `rust-toolchain.toml` pins `channel = "stable"`. Nothing enforces that premise: switching the toolchain to nightly would silently compile the vulnerable code while the ignore stays in place.

Fix: add a gate, a flake check or a deny wrapper, that fails while the RUSTSEC-2026-0620 ignore exists and `rust-toolchain.toml` stops saying `channel = "stable"`, with a negative fixture. Remove the gate together with the ignore when #1057 (the upgrade to curve25519-dalek 5.1 or later, blocked on age) lands.

Refs: #1056
