---
type: issue
state: open
created: 2026-12-07T00:05:23Z
updated: 2026-12-07T00:09:33Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1143
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:44.893Z
---

# [Issue 1143]: [ADR-0071 step S11: BM25 external statistics and fixed reduction-order tests](https://github.com/vig-os/tessera/issues/1143)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S11**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1140 (ADR-0071 step S8); #775
- **Acceptance proof:** BM25 external statistics and fixed reduction-order tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
