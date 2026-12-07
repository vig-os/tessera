---
type: issue
state: closed
created: 2026-12-07T00:02:42Z
updated: 2026-12-07T09:55:10Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1098
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:09.509Z
---

# [Issue 1098]: [ADR-0069 step 1: GC lease layout scaffolding; global provider ultimately requires layout 4](https://github.com/vig-os/tessera/issues/1098)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **1**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 300 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** ADR-0067 layout 2
- **Acceptance proof:** GC lease layout scaffolding; global provider ultimately requires layout 4. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
