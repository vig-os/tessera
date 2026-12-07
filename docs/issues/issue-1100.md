---
type: issue
state: closed
created: 2026-12-07T00:02:49Z
updated: 2026-12-07T09:55:11Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1100
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:08.467Z
---

# [Issue 1100]: [ADR-0069 step 3: Writer lock first, nonblocking GC lease, busy errors and concurrency tests](https://github.com/vig-os/tessera/issues/1100)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **3**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1099 (ADR-0069 step 2)
- **Acceptance proof:** Writer lock first, nonblocking GC lease, busy errors and concurrency tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
