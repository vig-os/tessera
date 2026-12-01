---
type: issue
state: open
created: 2026-12-01T17:09:18Z
updated: 2026-12-01T17:09:18Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1067
comments: 0
labels: feature, area:core, area:imaging
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:20.992Z
---

# [Issue 1067]: [ADR-0068 step 2: stored-level geometry resolver](https://github.com/vig-os/tessera/issues/1067)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **2**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1066 (step 1).
- **Acceptance proof:** Generated and imported per-level frames resolve; anisotropic 3x/7x transforms are handled. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
