---
type: issue
state: open
created: 2026-12-12T14:13:59Z
updated: 2026-12-12T14:13:59Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1217
comments: 0
labels: feature, area:docs, spike
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-12T16:29:11.637Z
---

# [Issue 1217]: [feat(format): make a .tsra self-locating for agents — real version, versioned release URL, in-archive README; AX spikes on how agents learn it](https://github.com/vig-os/tessera/issues/1217)

## Problem

A fresh agent (or person) handed a `.tsra` and nothing else gets the **context** but not the **data**:

- `file x.tsra` says *Zip archive*. Unzipped, `manifest.json` is readable and complete: shape, dtype, axes, chunks, rescale, unit, world affine, metadata, embedded schema. So far so good.
- `blocks/<name>` is tessera's own framing (length-prefixed `array/c/z/y/x` keys + pcodec payloads). It is not a plain Zarr directory store, so `zarr.open` cannot read it, and pcodec is not in a typical environment.
- Nothing inside the archive says **how to get a reader**. `manifest.json` has `producer: {"tool": "tessera", "version": "0.0.0"}`: no repository URL, no release, no format version, no read instructions. `mimetype` is `application/vnd.tessera`, which no agent recognises.

The agent therefore understands the product and then either stops or tries to reverse-engineer the block framing.

Observed on 2026-12-12 with a CT ingest (`tessera ingest dicom-series`) built via `nix run github:vig-os/tessera` at `027d6b3`. Every product recorded `producer.version = "0.0.0"`, while the latest release is `v0.1.0-alpha.9`. **The flake build does not stamp the real version**, so even a careful agent cannot tell which tool and format wrote the file.

## Proposal

### 1. Name the version, and point to where the tool is

In the sealed manifest (inside the seal, so it cannot drift):

- `producer.version`: the real crate version (`0.1.0-alpha.9`), plus the git revision for a non-release build. Never `0.0.0`.
- `format_version`: the on-disk format version, separate from the tool version (ties into #1189).
- `producer.source`: the repository URL, and `producer.release`: the **versioned** release URL for that exact version (for example `https://github.com/vig-os/tessera/releases/tag/v0.1.0-alpha.9`). Not `/releases/latest`, which 404s for pre-releases (#849) and would point a reader of an old file at a newer tool.

### 2. A plain-text entry point inside the archive

Write it from the writer, inside the seal: for example `README.md` at the archive root (or `aux/README.md`), generated per product. It holds:

- what this product is (product type, name, one line per block);
- that blocks are tessera-framed pcodec/Vortex, with a link to the format spec;
- **the one command to read it at the exact version**, for example
  `nix run github:vig-os/tessera/v0.1.0-alpha.9 -- tree x.tsra` / `-- slice x.tsra volume --index 100,:,: --format npy`,
  the installer URL for that release, and the Python package;
- for a collection: the same at the collection level, next to `collection.json`.

Name it `README.md`. That is what both agents and people open in a data archive. `AGENTS.md` is a code-repository convention, and a hidden `.agent.md` is skipped by most directory listings.

### 3. Run AX (agent-experience) spikes before fixing the design

Points 1 and 2 are a hypothesis. Measure it:

- Hand a fresh agent (no repo checkout, no prior context) a `.tsra` and a task ("what is the voxel size?", "render slice 100", "mean HU in this region"). Vary: Claude Code, Codex, an agent without a shell (claude.ai / desktop with MCP only), and a smaller model.
- Arms: today's file / manifest pointer only / plus in-archive `README.md` / plus a `tessera` skill or plugin installed / plus `tessera mcp` configured.
- Record: whether it reached the data, how many turns and tokens it took, wrong turns (reverse-engineering the framing, guessing the codec), and whether it fetched the **matching** tool version.
- Output: a short spike report and an ADR on the self-description contract.

## CLI vs MCP vs plugin

Recommendation: **CLI first, as the base everything else wraps.**

- **CLI** is the most general option. Every agent with a shell can use it (Claude Code, Codex, CI, scripts, people). `--help` documents itself. It can be fetched **by version from a URL**, which is the only kind of thing a pointer inside a file can name. An archive cannot configure an MCP client or install a plugin, but it can say "run this".
- **MCP** (`tessera mcp`, #327) is the same binary as a subcommand. It is what agents without a shell need, and it gives structured outputs. But it must be configured in the client ahead of time, so it cannot be discovered from the file alone. It complements the CLI and doesn't replace it.
- **Plugin / skill**: the richest guidance (when to use `slice` or `project`, how not to touch PHI fields), but tied to one harness. It should be a thin layer that teaches the CLI, not a separate implementation.

The AX spikes in point 3 should confirm or refute this order.

## Acceptance

- [ ] A writer built from a release or a flake stamps the real `producer.version` (no `0.0.0`) and `format_version`.
- [ ] The manifest carries the repository and versioned-release URLs inside the seal.
- [ ] Every product and collection carries a generated `README.md` with the exact-version read command.
- [ ] AX spike report plus an ADR on the self-description contract; CLI vs MCP vs plugin settled by its results.

Refs: #327 (MCP surface), #849 (install URL 404), #1189 (format freeze), #578 (discoverability of docs).

