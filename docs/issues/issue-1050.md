---
type: issue
state: open
created: 2026-11-30T20:46:04Z
updated: 2026-11-30T20:46:04Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1050
comments: 0
labels: docs
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:27.327Z
---

# [Issue 1050]: [docs(book): repositories.md line 124 exceeds the 120-character limit](https://github.com/vig-os/tessera/issues/1050)

PR #1047 added a 128-character line at `docs/book/src/repositories.md:124`. The repository's 120-character markdown limit does not cover the book in CI, so the line got through. Wrap the line, and extend the length check to `docs/book/` so it catches this next time.

Refs: #1040
