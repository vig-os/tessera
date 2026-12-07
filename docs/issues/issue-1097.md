---
type: issue
state: open
created: 2026-12-06T22:40:42Z
updated: 2026-12-06T22:40:42Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1097
comments: 0
labels: docs, adr
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-07T10:59:10.049Z
---

# [Issue 1097]: [docs(adr): wording cleanup in accepted ADR-0069/0070/0071](https://github.com/vig-os/tessera/issues/1097)

Nits from the review of PR #1058's accept round (head b834f99d):

- Leftover "proposed" wording in the now-Accepted ADRs: 0069:46 ("Proposed repository primitive"), 0069:80 ("layout 3 proposal"), 0070:84 ("ADR-0069's proposed layout 3"), 0071:397 ("this proposal"), 0071:496 ("this proposed native filesystem contract"). Uses that mean "unmeasured default numbers" are fine.
- `docs/adr/README.md`: the three rows say bare "Accepted". Use the neighbouring format "Accepted (owner, 2026-12-06)".
- Ragged line wraps: 0069:10-11, 0071:5-6.
- The accept commit also added three planned (○) rows to `tessera/docs/FEATURE-MATRIX.md` without mentioning them in its message. Check that they match the 52-step plan.

Refs: #944
