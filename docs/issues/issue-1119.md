---
type: issue
state: open
created: 2026-12-07T00:03:56Z
updated: 2026-12-07T00:08:49Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1119
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:58.055Z
---

# [Issue 1119]: [ADR-0070 step P3: Catalog/CAS, no file bypass; cross-domain commit refusal/tests](https://github.com/vig-os/tessera/issues/1119)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P3**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1118 (ADR-0070 step P2); ADR-0067 CAS
- **Acceptance proof:** Catalog/CAS, no file bypass; cross-domain commit refusal/tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
