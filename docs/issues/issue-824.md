---
type: issue
state: open
created: 2026-11-11T01:35:24Z
updated: 2026-12-07T15:21:26Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/824
comments: 1
labels: bug, priority:medium, area:integrity
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:50:17.170Z
---

# [Issue 824]: [bug(format): .tsra zip bytes differ per run — aux/provenance.json ingested_at is wall-clock, ignores --timestamp](https://github.com/vig-os/tessera/issues/824)

## Description

Repeated `tessera ingest dicom-series` runs over the same input give the **same `content_hash` and `manifest_hash`**: tested over 6 runs with `RAYON_NUM_THREADS ∈ {1, 4, 8}` plus repeats. But the **outer `.tsra` zip differs on every run**, so the file's sha256, rsync and dedup tools, and WORM or content-addressed archive stores see a new file each time.

## Root cause

- `aux/provenance.json` (unsealed) records `ingested_at` as the **wall-clock** time, not the value of the `--timestamp` flag.
- That is the **only** differing zip entry. `mimetype`, `manifest.json` and every block entry are byte-identical, with fixed 1980-01-01 zip timestamps.

## Expected

With `--timestamp` given, or with `SOURCE_DATE_EPOCH` set, the whole container is byte-reproducible. Wall-clock fields either take that value or are left out. The documentation should say which bytes are reproducible: seal only, or the whole container.

## Reproduce

Ingest any DICOM series twice, e.g. a public TCIA ACRIN-NSCLC-FDG-PET CT (DOI 10.7937/tcia.2019.30ilqfcl). Then `unzip -p` both outputs and diff the entries. Only `aux/provenance.json` differs.

## Related

#568 (Python pack writes no `aux/provenance.json`), #259 (self-contained `.tsra` with non-sealed members), #407 (signed `aux/` appendix).

## Changelog Category

Fixed

---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 03:21 PM_

Reproduced on the released alpha.9 binary, and it also happens on the `--spec` path. Two runs on identical inputs give the same `manifest_hash` but a different file sha256 (`308d39…` vs `7282f6…`), even though the example spec's comment promises "byte-identical `.tsra` files". `aux/provenance.json` also records the host name, which leaks the CI runner's hostname into a published artefact.

This blocks using `.tsra` as a published data-release package (vig-os/devkit#1754). GitHub/HF/OCI all compute sha256 over the file bytes, and a release pipeline needs that digest to be reproducible, or at least attestable after a single deterministic pack + sign step. Please honour `--timestamp` / `SOURCE_DATE_EPOCH` for `ingested_at`, and make the host field opt-in.


