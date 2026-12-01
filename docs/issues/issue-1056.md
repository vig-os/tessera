---
type: issue
state: closed
created: 2026-11-30T21:01:47Z
updated: 2026-12-01T00:54:16Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1056
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:25.334Z
---

# [Issue 1056]: [ci: cargo-deny rejects curve25519-dalek AVX-512 advisory](https://github.com/vig-os/tessera/issues/1056)

The unchanged Cargo.lock fails the existing CI lint gate in PR #1055:

https://github.com/vig-os/tessera/actions/runs/46511357255/job/142175289357

`cargo-deny` reports “Scalar Multiplication Arithmetic Bug in AVX-512 Backend” for `curve25519-dalek 4.1.3`, used through ed25519-dalek, x25519-dalek, ssh-key and age. The reported solution is an upgrade to >=5.1.0. Review the upstream dependency constraints and supported backend configuration before choosing the remediation.

The failure predates the Darwin-only HDF5 wiring in #1053; the workflow-only baseline already fails. No dependency or advisory policy changes are included in that fix.

