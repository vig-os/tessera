---
type: issue
state: open
created: 2026-12-07T00:05:26Z
updated: 2026-12-07T00:09:34Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1144
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:44.355Z
---

# [Issue 1144]: [ADR-0071 step S12: Committed-source/catalog metadata eviction to same-cut durable ranges](https://github.com/vig-os/tessera/issues/1144)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S12**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1138 (ADR-0071 step S6), #1139 (ADR-0071 step S7); #1124 (ADR-0070 step P8), #1125 (ADR-0070 step P9)
- **Acceptance proof:** Committed-source/catalog metadata eviction to same-cut durable ranges. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
