---
type: issue
state: open
created: 2026-12-07T00:03:22Z
updated: 2026-12-07T00:08:32Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1109
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:03.643Z
---

# [Issue 1109]: [ADR-0069 step 12: Caller-delta admission, spillable private lifetime, commit-equivalence](https://github.com/vig-os/tessera/issues/1109)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **12**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1106 (ADR-0069 step 9); #1108 (ADR-0069 step 11)
- **Acceptance proof:** Caller-delta admission, spillable private lifetime, commit-equivalence. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
