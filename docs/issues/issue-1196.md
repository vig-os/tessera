---
type: issue
state: open
created: 2026-12-07T19:33:40Z
updated: 2026-12-07T19:33:40Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1196
comments: 0
labels: chore, post-mvp
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-08T12:48:41.302Z
---

# [Issue 1196]: [release asset check follow-ups from #1195](https://github.com/vig-os/tessera/issues/1196)

From the review of PR #1195 (#1151 fix, head 94141a74):

- `.github/workflows/release.yml:300` `custom-check-release-assets` runs only after the release is published. On an immutable release, a missing `dist-manifest.json` therefore still ships publicly; only promotion to main is blocked. A check before publication would need a cargo-dist hook that doesn't exist yet. Track an upstream cargo-dist feature (a pre-publish custom job), or state the limit in the PR or docs.
- The fix relies on the job boundary between the manifest upload and the `announce` job. Nothing proves artifact listing is consistent across jobs; the post-publish check is the backstop.
- `.github/workflows/check-release-assets.yml:19` has no `timeout-minutes`.

Refs: #1151
