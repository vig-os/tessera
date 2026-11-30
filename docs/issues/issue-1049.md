---
type: issue
state: open
created: 2026-11-29T11:17:24Z
updated: 2026-11-29T11:17:24Z
author: github-actions[bot]
author_url: https://github.com/github-actions[bot]
url: https://github.com/vig-os/tessera/issues/1049
comments: 0
labels: bug, area:ci
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-11-30T11:02:56.760Z
---

# [Issue 1049]: [nix flake check: the nightly run on dev failed](https://github.com/vig-os/tessera/issues/1049)

The `nix flake check` run https://github.com/vig-os/tessera/actions/runs/46251875665 (schedule, `dev` at e2db1c06397aba83c6f0d57db252216456903f1a) failed.

Its `nix flake check` job names the leg that failed, and that leg's summary names the
checks. On a nightly, the cause is among the day's merges to dev. Close this issue
once a run passes again.
