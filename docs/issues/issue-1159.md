---
type: issue
state: open
created: 2026-12-07T08:04:23Z
updated: 2026-12-07T08:04:23Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1159
comments: 0
labels: chore
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-07T10:58:39.920Z
---

# [Issue 1159]: [GC lease follow-ups from #1154: non-unix docs, exclusive-path lock test, ADR fixture fidelity](https://github.com/vig-os/tessera/issues/1159)

Follow-ups from the final review of PR #1154 (ADR-0069 steps 1–3, head 490d7c21). None blocked the merge.

- **Non-unix support is undocumented.** `tessera-io` `repo.rs` `open_gc_lock` under `#[cfg(not(unix))]` returns Unsupported, so every repository operation fails on non-unix platforms. Windows is not a release target (`dist-workspace.toml:38`), but the CHANGELOG and book only say "Linux and macOS". State the limitation explicitly, or file the Windows path as its own design question.
- **Exclusive lock path untested for unsupported locking.** `gc_lease.rs` `unsupported_locking_refuses_full_admission` injects ENOLCK/EOPNOTSUPP only on the shared path. The exclusive `try_lock` in `gc_write_lease` has no such test.
- **Fixture is looser than ADR-0069 (~350–360).** "Hold a long commit at a gate" is approximated by a raw `flock` on `lock`, not a gated commit. The forget-plus-compaction → `GcBusy` case runs in one process; its cross-process variant has no compaction step. Both are fine for `flock`, but tighten them to the ADR text.
- **Missing docs.** `tessera-io` `durable.rs:106-107`: the `GcWriterAcquired` and `GcLeaseAcquired` seam events have no doc comments.
- **Test cost.** `isolated()` spawns an extra process per test even under nextest. Consider skipping it when the runner already isolates each test.

