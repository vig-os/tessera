---
type: issue
state: open
created: 2026-12-07T22:50:48Z
updated: 2026-12-07T22:50:48Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1198
comments: 0
labels: bug, area:ci
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:40.818Z
---

# [Issue 1198]: [nix flake check (x86_64-linux) exceeds its 120-minute job timeout under concurrent load](https://github.com/vig-os/tessera/issues/1198)

On 2026-12-07 the x86_64 `nix flake check` job hit its `timeout-minutes: 120` (`.github/workflows/nix-check.yml:225`) twice, on unrelated PRs:
- PR #1188: job 146777952343 failed with 'The job has exceeded the maximum execution time of 2h0m0s'. A re-run then passed.
- PR #1157: run 47859106705 started 18:47:40Z and was cancelled at 20:48:18Z with the same annotation.

On the same day the same job completed in 1h06m (#1162) and 1h29m44s (#1150). The timeout window excludes queue time (nix-check.yml:28), so the job itself is running slower. During those hours 3–5 PRs ran the full flake check at once, and GitHub had an Actions incident.

Wanted: the root cause, not a bigger timeout. Possible causes, unverified:
- concurrent large jobs share a ksb ARC node's CPU, disk or Nix store, so they run slower;
- the `nix-deps-cache` substitutes miss on dependency-bump branches (#1193 changes Cargo.lock), forcing cold builds.

Gather per-job evidence (job runtime split by phase, cache hit rate, how many jobs ran at once) before changing anything. If the cause is contention, cap how many flake checks run concurrently, or give large jobs dedicated runners. A larger `timeout-minutes` is the rejected patch.

Refs: #1188
