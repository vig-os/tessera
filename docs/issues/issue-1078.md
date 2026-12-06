---
type: issue
state: open
created: 2026-12-01T17:09:39Z
updated: 2026-12-06T02:53:48Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1078
comments: 1
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-06T09:52:24.456Z
---

# [Issue 1078]: [ADR-0068 step 7: conversion attestation and source inventory](https://github.com/vig-os/tessera/issues/1078)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **7**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1068 (step 3), #1077 (step 6c).
- **Acceptance proof:** A missing parent, missing facts or a mutated store fails. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
---

# [Comment #1]() by [gerchowl]()

_Posted on December 6, 2026 at 02:53 AM_

#1078 owns verification that each required `wsi` parent exists and is a verified sealed blob (ADR-0068 step 7); https://github.com/vig-os/tessera/pull/1094 checks pinned source-edge structure only.


