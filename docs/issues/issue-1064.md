---
type: issue
state: open
created: 2026-12-01T17:09:12Z
updated: 2026-12-01T17:09:12Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1064
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:22.557Z
---

# [Issue 1064]: [ADR-0068 step 0b: declared-root and package resolution for lane classification](https://github.com/vig-os/tessera/issues/1064)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **0b**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1063 (step 0a).
- **Acceptance proof:** Non-optional and aliased roots resolve; duplicate package identities resolve to (name, version, source) from the lockfile; selectors are version-free. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
