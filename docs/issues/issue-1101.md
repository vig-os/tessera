---
type: issue
state: open
created: 2026-12-07T00:02:53Z
updated: 2026-12-07T04:51:38Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1101
comments: 1
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:07.953Z
---

# [Issue 1101]: [ADR-0069 step 4: Statement context, complete read set and global token admission](https://github.com/vig-os/tessera/issues/1101)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **4**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1099 (ADR-0069 step 2), #1100 (ADR-0069 step 3); #1124 (ADR-0070 step P8)
- **Acceptance proof:** Statement context, complete read set and global token admission. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 04:51 AM_

Carry-over from the review of PR #1154 (steps 1-3): existing reads (CLI `log`/`read`/`export`, `get_manifest`) still take no GC lease, so a concurrent `gc` can remove objects mid-read. The book documents this only for history reads. Step 4's complete read set must cover these paths and update the book.

