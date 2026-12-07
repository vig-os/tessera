---
type: issue
state: open
created: 2026-12-07T00:04:14Z
updated: 2026-12-07T00:08:58Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1124
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:55.365Z
---

# [Issue 1124]: [ADR-0070 step P8: Token/read linearization/dependencies; cross-domain query refusal/tests](https://github.com/vig-os/tessera/issues/1124)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P8**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1121 (ADR-0070 step P5), #1122 (ADR-0070 step P6), #1123 (ADR-0070 step P7)
- **Acceptance proof:** Token/read linearization/dependencies; cross-domain query refusal/tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
