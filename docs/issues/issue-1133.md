---
type: issue
state: open
created: 2026-12-07T00:04:47Z
updated: 2026-12-07T23:00:29Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1133
comments: 3
labels: feature, area:core
assignees: none
milestone: none
projects: none
parent: 944
children: none
synced: 2026-12-08T12:49:07.827Z
---

# [Issue 1133]: [ADR-0071 step S1: Native v1/v2/macOS defaults, admission probes and metrics schema](https://github.com/vig-os/tessera/issues/1133)

Implements ADR-0071 (Accepted 2026-12-06, PR #1058), plan step **S1**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 400 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** ADR-0062 scan budgets
- **Acceptance proof:** Native v1/v2/macOS defaults, admission probes and metrics schema. Each proof is a test that fails without the change.

Parent: #944.

Refs: #944
---

# [Comment #1]() by [gerchowl]()

_Posted on December 7, 2026 at 11:34 AM_

On hold. S1 depends on ADR-0062's scan budgets, which were never implemented (#666 is open). It resumes once #666 step 1 (#1165) lands the first live `ScanBudget` with a real consumer. Dead-code placeholders are not allowed.

---

# [Comment #2]() by [gerchowl]()

_Posted on December 7, 2026 at 10:51 PM_

Unblocked: #666 step 1 (#1165, PR #1188) merged as cbd79e75. It provides the first live `ScanBudget`, which the `tessera_io::scan` planner consumes. Resuming S1.

---

# [Comment #3]() by [gerchowl]()

_Posted on December 7, 2026 at 11:00 PM_

Architect ruling, applying ADR-0071 D1 (L24-83):
- ADR-0062's `ScanBudget` stays row-based and infallible. `plan_scan` stays metadata-only and does not probe.
- S1 adds a separate, byte-based admission per executor. It probes native limits once and computes M and G per L77. Before any work it refuses with `MemoryLimitUnavailable` or `MemoryAdmissionUnavailable` (L56, L73, L78-81). Defaults need no caller caps (L57).
- The first consumer is the existing query entry point, which runs admission and reports the budget in the metrics schema.
- Reservations (S2) and spill (post-mvp) are not part of S1.

