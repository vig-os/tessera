---
type: issue
state: open
created: 2026-12-01T17:09:27Z
updated: 2026-12-01T17:09:27Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1072
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:18.403Z
---

# [Issue 1072]: [ADR-0068 step 5b: direct gzip and zstd decode adapters](https://github.com/vig-os/tessera/issues/1072)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **5b**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1071 (step 5a).
- **Acceptance proof:** Reference pixels match; corrupt or truncated chunks are refused. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
