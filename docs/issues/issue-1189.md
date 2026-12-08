---
type: issue
state: open
created: 2026-12-07T15:21:20Z
updated: 2026-12-07T15:21:20Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1189
comments: 0
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:43.941Z
---

# [Issue 1189]: [feat(format): freeze the on-disk format with a read-compatibility promise, so signed releases stay verifiable](https://github.com/vig-os/tessera/issues/1189)

### Motivation
Downstream publishers want to ship **signed, immutable** data releases as `.tsra` (vig-os/devkit#1754, the data release lane). A published GitHub release can never be replaced, so a release made today has to stay verifiable with the tessera that consumers install years from now. Right now it doesn't:

```
$ tessera (v0.1.0-alpha.9) verify old.tsra          # written + signed by alpha.5
error: unsupported layout: a pre-ADR-0066 (alpha) layout: `manifest.json` declares tessera_version "0.0.0" ...
There is no migration (ADR-0066 rule 10): re-ingest the product from its source
exit 1   (verify-sig --pubkey k.pub: exit 1 as well)
```

Both the old file and an alpha.9 file declare `tessera_version "0.0.0"`, so the version field can't tell the two layouts apart. `check_version` (`tessera-core/src/manifest.rs`) rejects only a *newer* major version, yet the reader refuses the *older* layout too. alpha.7 files still pass.

Because of this, devkit#1754 chose `archive+manifest` as its default package and keeps tessera as an **opt-in provider until this issue is resolved**.

### Proposed
1. Declare the frozen on-disk format with a distinct `tessera_version` (e.g. `0.1` or `1`), not `0.0.0`.
2. A written **read-compatibility promise**: every reader in a major line reads every file of that major line, and a major version stays readable for N years after its successor ships.
3. If a future layout change is unavoidable, ship a `tessera migrate` that re-seals the file *and* carries a migration provenance edge (cf. #965), instead of "re-ingest from source". Publishers no longer have the source.
4. Enforce it in CI with a corpus of files **written by each released version** that must verify forever (extends #636/#693). Today the conformance corpus is regenerated whenever the format changes, so it can't catch this.

### Acceptance
- [ ] Frozen format version is declared; readers refuse an unsupported major version with an actionable error.
- [ ] Compatibility promise is documented (SPEC + README).
- [ ] CI keeps a "written-by-release-N" corpus, and `verify` + `verify-sig` pass on every entry.
- [ ] The README's "keep your original data" warning is removed or scoped once the above holds.

Refs: vig-os/devkit#1754

