---
type: issue
state: open
created: 2026-12-07T00:05:36Z
updated: 2026-12-07T00:09:41Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1147
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:42.782Z
---

# [Issue 1147]: [ADR-0071 step S15: Multi-process quota, cancellation, crash and read-only conformance](https://github.com/vig-os/tessera/issues/1147)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S15**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1139 (ADR-0071 step S7); #1146 (ADR-0071 step S14)
- **Acceptance proof:** Multi-process quota, cancellation, crash and read-only conformance. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
