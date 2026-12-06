# Consuming Tessera (pre-release)

Tessera is pre-1.0 and iterates on the `dev` branch. Releases (`v0.1.0-alpha.N`) are published as
[GitHub Releases](https://github.com/vig-os/tessera/releases), but Tessera is **not** published to
crates.io / PyPI / npm — consume it directly from git or the Nix flake. All three paths below are verified
working.

> **`dev` or a release, not "whatever `main` is".** `dev` is the moving development branch. `main` is the
> latest release: after every release it is promoted to the newest `v<version>` tag
> ([RELEASING.md](RELEASING.md)), so it moves only when a release is cut. Pin a specific `v<version>` tag
> (or commit) for reproducible builds.

## Run the CLI (no install)

```bash
nix run github:vig-os/tessera/dev#tessera -- inspect study.tsra
```

## Add Tessera to your flake

```nix
{
  inputs.tessera.url = "github:vig-os/tessera/dev";   # or pin ?rev=<commit>
  outputs = { self, nixpkgs, tessera }:
    let
      system = "x86_64-linux";
      tsr = tessera.packages.${system};
    in {
      packages.${system}.default = tsr.tessera;   # the CLI as your package / devShell PATH
      packages.${system}.wheel = tsr.wheel;       # the reproducible Python wheel
    };
}
```

The flake exposes `packages.<system>.{tessera,tessera-cloud,wheel}` and `apps.<system>.tessera`
(`nix run`). Nix supplies the whole runtime closure (including libhdf5), so a flake consumer needs no
system native dependencies.

## Depend on the library crates (Rust)

```toml
[dependencies]
tessera-core = { git = "https://github.com/vig-os/tessera", branch = "dev" }
tessera-io   = { git = "https://github.com/vig-os/tessera", branch = "dev" }
```

The cargo workspace is nested under `tessera/`; plain cargo `git` dependencies discover the member
crates fine (no root `Cargo.toml` needed). Native build dependencies a Rust consumer inherits:

- `tessera-core` — pure Rust, no native deps.
- `tessera-io` — pulls the Vortex stack, so it needs `libclang` (bindgen) at build time.
- `tessera-ingest` — defaults to generic readers without libhdf5. Enable `dicom` or `hdf5` for vendor
  input, or `full` for every reader. Only `hdf5` requires native libhdf5 via `pkg-config`;
  `static-hdf5` implies `hdf5` and vendors it (needs CMake + a C compiler).

The Nix dev shell provides all of these; outside Nix, install them yourself.

## What isn't wired yet

crates.io, PyPI, and npm publishing are intentionally deferred until the format settles. When wired,
`cargo add tessera-io` / `pip install tessera` will work; until then, use the git/flake refs above.
