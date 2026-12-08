---
type: issue
state: open
created: 2026-12-07T00:03:53Z
updated: 2026-12-07T11:19:47Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1118
comments: 1
labels: feature, area:io
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-08T12:49:15.960Z
---

# [Issue 1118]: [ADR-0070 step P2: Framed domain record, sequence/length/hash validation and corruption tests](https://github.com/vig-os/tessera/issues/1118)

Implements ADR-0070 (Accepted 2026-12-06, PR #1058), plan step **P2**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1117 (ADR-0070 step P1); #905 encoding
- **Acceptance proof:** Framed domain record, sequence/length/hash validation and corruption tests. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 11:19 AM_

Carry-over from the final review of P1 (PR #1160, head 2be1d0d6), all due by P7:
- `repo.rs:76-77`: the domain module is `#[cfg(all(test, unix))] pub(crate)`. The first step that uses it outside tests must make it `#[cfg(unix)] pub(crate)`.
- `domain.rs:31-33,120-124`: mark the `AFTER_LOCK` test hook `#[cfg(test)]` before the module goes live.
- `domain.rs:191-193`: the permission-denied test fails as root. Skip it explicitly when euid is 0, and say why in the skip.
- `CHANGELOG.md:12`: until P7, describe the entry as "reserved for ADR-0070".
**Blocked on design:** P2's framed domain record depends on the #905 journal row encoding (ADR-0070:70-80), and #905 has no accepted ADR yet.

