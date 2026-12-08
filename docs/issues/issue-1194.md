---
type: issue
state: open
created: 2026-12-07T17:48:11Z
updated: 2026-12-07T17:48:11Z
author: vigos-devkit-upgrade[bot]
author_url: https://github.com/vigos-devkit-upgrade[bot]
url: https://github.com/vig-os/tessera/issues/1194
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:41.853Z
---

# [Issue 1194]: [chore(devkit): automated devkit upgrade is failing](https://github.com/vig-os/tessera/issues/1194)

<!-- devkit-upgrade-failure -->

The managed devkit-upgrade workflow is failing, so this repo has stopped adopting new devkit releases.

- Run: https://github.com/vig-os/tessera/actions/runs/47882539420
- Failing step: Publish the adoption commit via API (verified)
- Pinned devkit version: 1.17.0
- Target devkit version: 1.19.2
Nothing was pushed: the adoption branch only reaches the remote once the upgrade commit is published, so there is no half-applied state to clean up. Fix the cause and re-run the workflow (or dispatch it with an explicit version) — this issue is filed, updated and closed by the workflow itself.
