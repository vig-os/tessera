---
type: issue
state: open
created: 2026-11-30T20:47:31Z
updated: 2026-11-30T20:47:31Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1052
comments: 0
labels: bug, area:ci
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:26.855Z
---

# [Issue 1052]: [ci: hdf5-no-spawn guard exempts tessera-cli/tests/ without enforcing the exemption](https://github.com/vig-os/tessera/issues/1052)

The `hdf5-no-spawn` guard from PR #1046 (#1043) skips all of `tessera-cli/tests/` (`scripts/check-hdf5-no-spawn.py:4-5,70-71`). The skip assumes those tests never open HDF5 in the parent process, but nothing enforces that. `hdf5-metno` is a CLI dev-dependency (`tessera-cli/Cargo.toml:104`), and those tests already spawn the CLI with `Command` (`tests/migrate_petct_study.rs:24-27`). A future test there that opens HDF5 and spawns a process would reproduce #1041 and still pass the guard.

Fix: replace the directory skip with a positive rule: `tessera-cli/tests/` must not reference `hdf5`. Add a negative fixture for it in `scripts/tests/test_hdf5_no_spawn.py`.

Also in the same file: make `flake.nix:1842` and `1843` use the same path form (one uses `${self}/scripts`, the other `${./scripts}`).

Refs: #1043
