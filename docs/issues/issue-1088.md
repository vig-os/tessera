---
type: issue
state: open
created: 2026-12-02T13:37:01Z
updated: 2026-12-02T13:37:01Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1088
comments: 0
labels: bug, area:core, area:integrity
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-02T23:51:07.172Z
---

# [Issue 1088]: [sensitivity tiers: the format cannot tell a declared Public field from an unclassified one](https://github.com/vig-os/tessera/issues/1088)

Found reviewing ADR-0071 (PR #1058). In the current on-disk format, ADR-0040 §1's sensitivity tier cannot say whether it was **declared**:

- `Column.sensitivity` (`tessera-core/src/block/table.rs`) is `skip_serializing_if = "is_public"`, so a deliberately Public column is never written and reads back exactly like an unclassified one.
- `FieldSpec.sensitivity` (`tessera-core/src/schema.rs:130`) is plain `#[serde(default)]` and always serialised, and `FieldSpec::new` defaults it to Public (`schema.rs:181`). So a schema built in code without anyone choosing a tier is sealed claiming an explicit Public.

Effect: any PHI-hygiene decision that depends on "this field was classified as public" (redaction, export, `share`, audit) can be fooled by a default. ADR-0071 no longer depends on this: the owner chose to encrypt all spill (2026-12-02). ADR-0040's other consumers still do.

Needs a design decision (an ADR-0040 amendment), not a patch. For example: an explicit `unknown`/unclassified tier as the default for both types; `FieldSpec::new` not defaulting to Public; `Column` writing every declared tier. This is an alpha, so a format change is allowed and needs no migration verb. State the corpus and seal impact.

Refs: #944
