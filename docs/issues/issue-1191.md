---
type: issue
state: open
created: 2026-12-07T15:21:23Z
updated: 2026-12-07T15:21:23Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1191
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:42.932Z
---

# [Issue 1191]: [feat(core): sealed release identity and per-member sha256, so published .tsra releases bind their tag and verify against server-side digests](https://github.com/vig-os/tessera/issues/1191)

### Motivation
When a `.tsra` is a published data release (vig-os/devkit#1754), consumers need two things the format doesn't yet give them.

**A. Release identity inside the seal.** The ADR-0037 envelope binds `{alg, key_id, manifest_hash, signer, signed_at, key_format}` and nothing about *which release* the file is. A genuine older release served as `data-2026.12.1` still passes `verify-sig`. Sealed metadata works today (`--meta release=…` changes `manifest_hash`), but there's no convention a verifier can rely on.

**B. sha256 per member.** Every distribution target computes **sha256** server-side: GitHub `.assets[].digest`, HF LFS oids, OCI digests. Tessera's per-block digests are blake3. Without a sealed sha256 per member:
- a mirror holding the **unpacked** files (the HF recipe in #1754) can't be checked against signed data;
- a stdlib-only consumer (`zipfile` + `hashlib`) can't verify without a blake3 dependency.

Related: tessera's `verify` passes when the signature is absent, and `aux/` (where an embedded signature lives, ADR-0042) is unsealed. A release verifier must therefore always run `verify-sig --pubkey <committed> --require-signer <id>`. That should be documented as the release-verification recipe.

### Proposed
1. A reserved, schema-validated sealed `extra.release = {version, tag, repo}`. `verify-sig` gains `--expect-release <tag>`, which fails closed on a mismatch.
2. An optional sealed per-member `sha256` (in `BlockRef` or `extra.sha256`), written at pack time and checked by `verify` when present.
3. A "verifying a published release" section in the docs: the exact command sequence, fail-closed on a missing signature.

### Acceptance
- [ ] `verify-sig --expect-release data-2026.12.1` fails on a file sealed as `data-2026.12.0`.
- [ ] A `.tsra` packed with sha256 enabled verifies with the Python reference reader using only `zipfile` + `hashlib` for the sha256 path.
- [ ] Docs carry the release-verification recipe.

Refs: vig-os/devkit#1754

