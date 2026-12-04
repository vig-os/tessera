---
type: issue
state: open
created: 2026-12-03T09:12:54Z
updated: 2026-12-03T09:13:02Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1091
comments: 1
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-04T02:50:30.030Z
---

# [Issue 1091]: [Codec governance: lossless-by-default (lossy only by explicit flag + recorded derivation), string-compression spike on Vortex internals, pinned codec allowlist reviewed at every upstream release](https://github.com/vig-os/tessera/issues/1091)

## Owner direction (2026-12-03)

Tessera needs explicit codec governance:
- **Provenance is mandatory**, and **no data loss by default**.
- **Lossy only under explicit flags,** never the default.
- **String compression is wanted.** Test it more thoroughly against what Vortex uses internally.
- **Revisit at every Vortex release:** the offered codecs are *pinned*, and changes are adopted deliberately.

## 1. Lossless-by-default policy (ADR)
- **Default:** every codec in the normalized set is lossless and round-trip exact: pcodec, zstd, FSST, dictionary, `tsra.jpeg` / `tsra.jxl-jbr` / `tsra.jxl`, per #1090.
- **Lossy codecs** (lossy JPEG XL, quantisation, float truncation) are allowed only with an explicit opt-in flag at write time, for example `--allow-lossy=<codec>:<params>`. The manifest then records:
  - a **lossy derivation** (codec, parameters, error bound or quality metric);
  - a provenance edge to the lossless source, or to its content hash, per #965;
  - a product-level `lossless: false` marker that readers surface.
- **The seal covers the declared semantics.** A lossy product can never be mistaken for, or verified as, the lossless one.
- **Tests:**
  - the default write path rejects lossy codecs;
  - a round-trip exactness test per lossless codec;
  - a lossy write without the flag fails.

## 2. String compression: measure what Vortex does internally
Context: #628 (string-heavy tables are ~3× larger than Parquet; normalize forbids `vortex.zstd`; FSST only). A spike that inventories and benchmarks Vortex's string encodings at the pinned version:
- **Encodings:** FSST, dictionary, run-end/RLE, zstd/compact, and any others.
- **Per encoding:**
  - size and encode/decode speed;
  - random-take cost;
  - determinism (same input → same bytes, across runs, hosts and architectures);
  - format stability across Vortex versions.
- **Corpora:**
  - JSON text columns;
  - low-cardinality categoricals (class labels, states);
  - mixed free text;
  - identifiers and hashes.
- **Output:**
  - which string encodings join the normalized set, and under which conditions;
  - a documented rule for users (e.g. dictionary-encode low-cardinality strings; keep JSON in the manifest; zstd/compact for bulk text if admitted).

## 3. Pinned codec set + review at every Vortex (and pcodec/libjxl) release
- **A versioned codec allowlist per tessera format version:**
  - codec id, implementation, version range;
  - deterministic: yes/no;
  - lossless: yes/no;
  - the read-compat guarantee.
- **Readers must decode every codec ever admitted in a released format version** (archival guarantee). Removing a codec requires a format-version bump plus a migration record (#965).
- **Release-review checklist,** triggered by every upstream Vortex release (and pcodec, libjxl, libjpeg-turbo):
  1. diff the offered encodings and defaults;
  2. run the codec bench suite (size, speed, random take) on the standard corpora;
  3. check determinism and cross-version decode of existing sealed fixtures (golden files);
  4. check security advisories (cf. #684 zstd advisories);
  5. decide: keep the pin, bump it, or admit/retire codecs. The decision is recorded as an ADR note.
- **Automation:** a scheduled CI job (renovate/dependabot on the Vortex pin + a bench workflow) opens the review issue with the bench diff attached.

Related: #628 (strings), #828 (per-column codec profiles), #796 (archival re-encode profile), #965 (migration/equivalence record), #1090 (image codecs), #684 (zstd advisories).

---

# [Comment #1]() by [gerchowl]()

_Posted on December 3, 2026 at 09:13 AM_

Overlap found after filing:
- **#638** already covers 'vortex canary on every upstream release + changelog review checklist'. §3 here extends it with the codec-allowlist decision, golden-file cross-version decode, and the same review for pcodec, libjxl and libjpeg-turbo. Merge §3 into #638 if preferred.
- **#758 / #480:** the Vortex fork pin carries determinism fixes. Any codec admitted to the normalized set must stay deterministic under the pinned build; #758 shows dependents can silently lose those fixes. That needs to be a release-review check too.

