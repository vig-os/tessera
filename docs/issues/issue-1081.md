---
type: issue
state: open
created: 2026-12-01T17:09:46Z
updated: 2026-12-01T17:09:46Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1081
comments: 0
labels: feature, area:imaging, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:13.172Z
---

# [Issue 1081]: [ADR-0068 step 10: pyramid lifecycle integration](https://github.com/vig-os/tessera/issues/1081)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **10**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 300 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1067 (step 2), #1080 (step 9).
- **Acceptance proof:** Group reads, level-0 cascade and orphan hints (#956). Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
