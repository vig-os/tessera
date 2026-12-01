---
type: issue
state: open
created: 2026-11-30T20:49:50Z
updated: 2026-11-30T20:56:09Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1053
comments: 0
labels: bug, area:ci
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:26.359Z
---

# [Issue 1053]: [fix(nix): aarch64-darwin flake build fails — hdf5-metno-sys build.rs:630 cannot locate HDF5](https://github.com/vig-os/tessera/issues/1053)

## Defect

`nix build github:vig-os/tessera#tessera` on `aarch64-darwin` at `v0.1.0-alpha.8` (`e2db1c06`) fails
in the `tessera-deps` crane derivation:

```
hdf5-metno-sys v0.12.2 build.rs:630 — Unable to locate HDF5 root directory and/or headers
```

The `aarch64-linux` and `x86_64-linux` legs build the same derivation successfully, so the
root cause is darwin-specific.

## Why today's flake wiring doesn't cover this

`commonArgs` passes `pkgs.hdf5` through `buildInputs` and relies on `hdf5-metno-sys` to find it
via pkg-config (`flake.nix:438-439`, and the comment at `flake.nix:803-806` that says *do not set
HDF5_DIR — nix splits hdf5 headers into a separate `dev` output, so a single root lacks
`include/`*). The crate's own fallback chain tries `HDF5_DIR`, then `brew --prefix hdf5`, then
`pkg-config`. In the nix build sandbox:

- `HDF5_DIR` is intentionally unset (comment above).
- Homebrew isn't present in the sandbox.
- `pkg-config` must therefore be the hit — and on aarch64-darwin the pkg-config `.pc` from
  `pkgs.hdf5` isn't on `PKG_CONFIG_PATH`, or the crate's probe uses the C++ `.pc` (`hdf5-cpp`) that
  nixpkgs darwin may not expose with the same name, so the probe falls off the chain and build.rs:630
  fires.

The flake has no darwin branch in `commonArgs` / `tessera-cli` (`grep -n 'darwin' flake.nix` prints
one hit, at `flake.nix:167`, which is a Linux-only check gate unrelated to this). `#545` is a
separate problem (eachDefaultSystem includes `x86_64-darwin`, which nixpkgs 26.11 dropped —
evaluation only).

## The two macOS release issues are about something else

`#838` and `#650` cover `MACOSX_DEPLOYMENT_TARGET` on the **cargo-dist** darwin legs (the
vendored-static-HDF5 build in `release.yml`), not the nix flake path. Both are still open.

## Repro

```bash
nix build github:vig-os/tessera/e2db1c06#tessera --system aarch64-darwin -L
```

Expected: same binary the linux legs produce.
Actual: `tessera-deps` fails at `hdf5-metno-sys` build.rs:630.

## Fix (proposed)

Pick one; the first is cheapest.

1. On darwin, export `PKG_CONFIG_PATH` so `hdf5-metno-sys`'s pkg-config probe hits
   `${pkgs.hdf5.dev}/lib/pkgconfig` — set it in `commonArgs` for `stdenv.hostPlatform.isDarwin`
   only, matching the devShell's implicit setup. If the darwin `.pc` is missing / mis-named,
   file against nixpkgs.
2. Set `HDF5_DIR` on darwin against a single root that exposes `include/` + `lib/` (the inverse of
   the linux comment at `flake.nix:803-806`). Requires joining `hdf5` + `hdf5.dev`.
3. Switch the flake's darwin `tessera-cli` package to `features = ["static-hdf5"]` (the cargo-dist
   path), accepting the ~CMake HDF5 build cost — same route the README documents as *self-contained*
   for `cargo install` on any system.

Workaround while this is open:

```bash
cargo install --git https://github.com/vig-os/tessera --rev e2db1c06 \
  --features static-hdf5 tessera-cli
```

(`README.md:50-52`, `docs/CONSUMING.md:53`) is the documented self-contained route and does not
depend on the nix flake. It needs CMake + a C compiler, builds a vendored HDF5 2.2.0, and is used
by the release binaries.

## Not yet verified

- Whether `${pkgs.hdf5.dev}/lib/pkgconfig/hdf5.pc` is present on darwin in the pinned nixpkgs. This
  needs an aarch64-darwin host; no CI leg builds darwin today.
- Whether an `aarch64-darwin` devShell entry (`nix develop`) hits the same wall — the devShell's
  `buildInputs` are the same `hdf5`, so a reproduction from the devShell would confirm the
  pkg-config path, not only the crane sandbox.

Refs: #838

