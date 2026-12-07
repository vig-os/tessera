---
type: issue
state: open
created: 2026-12-06T21:10:30Z
updated: 2026-12-06T21:10:30Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1095
comments: 0
labels: chore, area:ci
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-07T10:59:11.166Z
---

# [Issue 1095]: [ci(darwin): cache the nix-darwin build and run darwin tests](https://github.com/vig-os/tessera/issues/1095)

Follow-up nits from the review of PR #1055 (#1053 darwin HDF5_DIR fix):

- `.github/workflows/nix-darwin.yml:5-18` has no Nix cache, so every run is a ~39-minute cold build. The PR `paths` trigger includes `tessera/Cargo.lock` and `**/Cargo.toml`, so every Renovate dependency bump costs a 40-minute macOS run. Add a binary cache, or narrow the PR trigger and rely on the weekly cron.
- The darwin job builds the package and enters the shell, but it runs no tests: `workspace-test` is unexercised on aarch64-darwin. Either add it (cost-bounded) or document the support level as "package and shell" explicitly.
- `flake.nix` comments (~425-427, ~833-836) cite exact `build.rs` line numbers in hdf5-metno-sys 0.12.2. Describe the behaviour ("macOS skips pkg-config; reads HDF5_DIR") so the comments survive the next bump.
- Minor: `ingest-gate-a-reduced` (`--no-default-features`) still receives `HDF5_DIR` through `commonArgs`. This is harmless (it already has hdf5 in its build inputs on dev); decide deliberately whether it belongs with the lean sets.

Refs: #1053
