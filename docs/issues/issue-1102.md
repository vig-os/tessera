---
type: issue
state: open
created: 2026-12-07T00:02:56Z
updated: 2026-12-07T00:08:19Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1102
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:07.406Z
---

# [Issue 1102]: [ADR-0069 step 5: Register P9 source adapter in the provider; validate and propagate token coverage](https://github.com/vig-os/tessera/issues/1102)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **5**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1101 (ADR-0069 step 4); #1125 (ADR-0070 step P9)
- **Acceptance proof:** Register P9 source adapter in the provider; validate and propagate token coverage. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
