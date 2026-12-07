---
type: issue
state: open
created: 2026-12-01T17:09:12Z
updated: 2026-12-07T10:18:14Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1064
comments: 6
labels: feature, area:ingest
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-07T10:59:24.748Z
---

# [Issue 1064]: [ADR-0068 step 0b: declared-root and package resolution for lane classification](https://github.com/vig-os/tessera/issues/1064)

Implements ADR-0068 (Accepted 2026-12-01, PR #1059), plan step **0b**. Read the ADR section for this step before starting; it is the spec.

- **Budget:** about 350 diff lines; report `BLOCKED: propose split` if it grows past that.
- **Depends on:** #1063 (step 0a).
- **Acceptance proof:** Non-optional and aliased roots resolve; duplicate package identities resolve to (name, version, source) from the lockfile; selectors are version-free. Each proof is a test that fails without the change.

Parent: #1054.

Refs: #1054
---

# [Comment #1]() by [gerchowl]()

_Posted on December 6, 2026 at 09:38 PM_

Carry-over from the review of PR #1093 (step 0a): consider giving `Classification::Excluded` a reason type instead of a bare `&'static str`, and turn the private `lane!` macro's `//` comment into a `///` doc comment.

---

# [Comment #2]() by [gerchowl]()

_Posted on December 7, 2026 at 02:22 AM_

Part 2 must support renamed dependency keys for owners that depend on multiple versions of the same package; part 1 deliberately retains a typed refusal for these ambiguous owner edges.


---

# [Comment #3]() by [gerchowl]()

_Posted on December 7, 2026 at 02:42 AM_

Nits from the review of #1153 for part 2: the rustdoc at decode_path.rs:469-470 should describe the current behaviour of `resolve(name, Some(v))` without history ("now returns… earlier implementation…" belongs in the CHANGELOG). Split the parse-error and `declared_only` assertions out of `declared_non_optional_and_workspace_alias_roots_resolve` into their own test.

---

# [Comment #4]() by [gerchowl]()

_Posted on December 7, 2026 at 05:26 AM_

Carry-over from the review of PR #1155 (part 2a), for part 2b: (1) docs at backends.rs:121, decoder.rs:195/219/230 and the CHANGELOG line "Resolution refusals propagate to sealing and `info`" describe refusals 2a cannot raise; 2b makes them true and adds a test that a refusal propagates to sealing and `info`. (2) linked.rs:80-82: move the new paragraph below `version_of`'s one-line summary. (3) decode_path.rs:470: refer to part 2b, or drop the history. (4) `fallible_api_preserves_in_tree_absence_and_recipe_bytes` checks less than its name says (NPY and in-tree/unknown backends only); rename or broaden it.

---

# [Comment #5]() by [gerchowl]()

_Posted on December 7, 2026 at 07:27 AM_

Part 2 is now three PRs: 2a (#1155, merged) the fallible decoder API; 2b, root/selector API and renamed-key resolution (Refs); 2c, decoder/gate wiring, fallback removal, and refusal propagation through sealing and `info` with the remaining nits (Closes #1064). Each stays within the 400-line review limit.

---

# [Comment #6]() by [gerchowl]()

_Posted on December 7, 2026 at 09:45 AM_

Carry-over from the review of PR #1158 (part 2b), for part 2c:
- `tessera-ingest/Cargo.toml:35`: `semver = "1"` is pinned directly; move it to `[workspace.dependencies]` and reference it with `.workspace = true`.
- `decode_path.rs:640`: manifest `git`/`registry`/`path` keys aren't used when matching, so the same package from two sources at matching versions always refuses. That's safe, but the rustdoc should say so.
- `decode_path.rs:643`: `VersionReq::matches` skips prereleases, so a key locked to an unmentioned prerelease refuses. Document it and add a test.
- `CHANGELOG.md:18`: `declared_lane_roots` returns `Vec<(String, KeyedRoots)>`, not `KeyedRoots`.
- `[target.*.dependencies]` and build-dependency keys still refuse as "not a dependency key". Decide in 2c: support them, or document the refusal.

