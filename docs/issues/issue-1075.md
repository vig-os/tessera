---
type: issue
state: open
created: 2026-12-01T17:09:33Z
updated: 2026-12-01T17:09:33Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1075
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:16.716Z
---

# [Issue 1075]: [ADR-0068 step 6a: required-decoder adapter registry](https://github.com/vig-os/tessera/issues/1075)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **6a**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1065 (step 0c), #1074 (step 5d).
- **Acceptance proof:** Codec dispatch is an exhaustive match over the registry enum (no wildcard, no separate dispatch path). Required descriptors: a missing or empty descriptor fails, and a crate omitted from both the roots and `executed` (double omission) fails. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
