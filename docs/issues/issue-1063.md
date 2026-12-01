---
type: issue
state: open
created: 2026-12-01T17:09:09Z
updated: 2026-12-01T17:09:09Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1063
comments: 0
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-01T18:35:23.116Z
---

# [Issue 1063]: [ADR-0068 step 0a: per-lane decoder classification replaces the global IN_DIGEST/EXCLUDED tables](https://github.com/vig-os/tessera/issues/1063)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **0a**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** none.
- **Acceptance proof:** Existing lanes' pre-images, decoder digests and corpus `manifest_hash`es stay byte-identical; no corpus refresh. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
