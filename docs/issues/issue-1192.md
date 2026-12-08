---
type: issue
state: open
created: 2026-12-07T15:21:25Z
updated: 2026-12-07T15:21:25Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1192
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:42.368Z
---

# [Issue 1192]: [build(release): ship cloud-enabled release binaries (push/pull) and stop pointing install docs at the tessera-cli crate name](https://github.com/vig-os/tessera/issues/1192)

### Motivation
`tessera push`/`pull` (OCI, with the signature carried as a second layer) is the natural air-gapped distribution path for data releases (vig-os/devkit#1754). But the released CLI binaries (cargo-dist, v0.1.0-alpha.9) report `"cloud": false`, so those verbs aren't available to anyone installing a release; they need a source build.

A related install hazard: the crates.io name **`tessera-cli` belongs to an unrelated project**, so `cargo install tessera-cli` / `cargo binstall tessera-cli` (as the README suggests) install the wrong tool.

### Proposed
1. Build the release binaries with `cloud` (or ship a `-cloud` variant), and record the enabled features in `tessera info --json`.
2. Fix the install docs: install from the vig-os GitHub release (installer script + `.sha256`), never by crate name, until a crate name is secured.

### Acceptance
- [ ] `tessera push` / `pull` work from the released binary.
- [ ] README no longer suggests `cargo install tessera-cli` / `cargo binstall tessera-cli`.

Refs: vig-os/devkit#1754

