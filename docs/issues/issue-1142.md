---
type: issue
state: open
created: 2026-12-07T00:05:19Z
updated: 2026-12-07T00:09:31Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1142
comments: 0
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-07T10:58:45.441Z
---

# [Issue 1142]: [ADR-0071 step S10: Exact ranking spill adapter and deterministic score ordering](https://github.com/vig-os/tessera/issues/1142)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S10**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1140 (ADR-0071 step S8); #769
- **Acceptance proof:** Exact ranking spill adapter and deterministic score ordering. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
