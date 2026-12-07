---
type: issue
state: open
created: 2026-12-07T00:03:39Z
updated: 2026-12-07T00:08:41Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1114
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:59:00.881Z
---

# [Issue 1114]: [ADR-0069 step 17: Three hybrid SQL patterns, spill oracle and optimizer boundaries](https://github.com/vig-os/tessera/issues/1114)

Implements ADR-0069 (Accepted 2026-12-06, PR #1058), plan step **17**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1110 (ADR-0069 step 13), #1111 (ADR-0069 step 14), #1112 (ADR-0069 step 15), #1113 (ADR-0069 step 16); #1146 (ADR-0071 step S14)
- **Acceptance proof:** Three hybrid SQL patterns, spill oracle and optimizer boundaries. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
