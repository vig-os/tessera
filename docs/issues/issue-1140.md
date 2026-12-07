---
type: issue
state: open
created: 2026-12-07T00:05:12Z
updated: 2026-12-07T00:09:27Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1140
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:46.624Z
---

# [Issue 1140]: [ADR-0071 step S8: Newest-per-key external resolver, shadow keys and base anti-join](https://github.com/vig-os/tessera/issues/1140)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S8**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1138 (ADR-0071 step S6), #1139 (ADR-0071 step S7); #1103 (ADR-0069 step 6), #1104 (ADR-0069 step 7), #1105 (ADR-0069 step 8)
- **Acceptance proof:** Newest-per-key external resolver, shadow keys and base anti-join. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
