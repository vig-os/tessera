---
type: issue
state: open
created: 2026-12-07T17:48:11Z
updated: 2026-12-21T13:45:27Z
author: vigos-devkit-upgrade[bot]
author_url: https://github.com/vigos-devkit-upgrade[bot]
url: https://github.com/vig-os/tessera/issues/1194
comments: 2
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-22T08:27:46.642Z
---

# [Issue 1194]: [chore(devkit): automated devkit upgrade is failing](https://github.com/vig-os/tessera/issues/1194)

<!-- devkit-upgrade-failure -->

The managed devkit-upgrade workflow is failing, so this repo has stopped adopting new devkit releases.

- Run: https://github.com/vig-os/tessera/actions/runs/47882539420
- Failing step: Publish the adoption commit via API (verified)
- Pinned devkit version: 1.17.0
- Target devkit version: 1.19.2
Nothing was pushed: the adoption branch only reaches the remote once the upgrade commit is published, so there is no half-applied state to clean up. Fix the cause and re-run the workflow (or dispatch it with an explicit version) — this issue is filed, updated and closed by the workflow itself.
---

# [Comment #1]() by [vigos-devkit-upgrade[bot]]()

_Posted on December 14, 2026 at 11:46 PM_

The devkit upgrade failed again.

- Run: https://github.com/vig-os/tessera/actions/runs/49422439115
- Failing step: Publish the adoption commit via API (verified)
- Pinned devkit version: 1.17.0
- Target devkit version: 1.20.0

---

# [Comment #2]() by [vigos-devkit-upgrade[bot]]()

_Posted on December 21, 2026 at 01:45 PM_

The devkit upgrade failed again.

- Run: https://github.com/vig-os/tessera/actions/runs/50813864887
- Failing step: Publish the adoption commit via API (verified)
- Pinned devkit version: 1.17.0
- Target devkit version: 1.20.0

