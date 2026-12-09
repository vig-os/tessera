---
type: issue
state: open
created: 2026-12-07T23:02:04Z
updated: 2026-12-08T14:54:41Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1199
comments: 1
labels: feature
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-09T14:14:20.461Z
---

# [Issue 1199]: [ADR-0072 step J1: Metadata/catalog references, digest/limits and rejection goldens](https://github.com/vig-os/tessera/issues/1199)

Implements ADR-0072 (`docs/adr/0072-commit-log-journal.md`, Accepted 2026-12-07, owner decisions O1=A, O2=A, O3=A and budget option B), plan step **J1**. The ADR's plan table and the sections it cites are the spec.

- **Change:** Metadata/catalog references, digest/limits and rejection goldens
- **Depends on:** P1 domain identity
- **Maps to ADR-0070 step:** P2a -> P2
- **Cap:** 350 changed lines, including tests and docs. Hand-written lines count; generated files sit in their own commit, and every commit builds `--locked`. If it grows past the cap, report `BLOCKED: propose split`.
- **Acceptance:** the gates the ADR names for J1. Each proof is a test that fails without the change.

Parent: #905. Related: #944, ADR-0070 draft PR #1160.

Refs: #905
---

# [Comment #1]() by [gerchowl]()

_Posted on December 8, 2026 at 02:54 PM_

Owner decision (2026-12-08), filling a gap in ADR-0072 D1. In the schema identity hash `BLAKE3(JCS({path, S, key_ordinals}))`, **S is the ordered array of the column value contracts** `{name, dtype, nullable, unit, scale, referencing}`. These are exactly the fields `same_value_contract` compares (`tessera-core/src/block/table.rs:214`). Absent optional fields are written as explicit JSON `null`, and codecs and descriptive annotations are excluded. Record it in ADR-0072 as an amendment in the J1 commit.

