---
type: issue
state: open
created: 2026-12-09T00:31:11Z
updated: 2026-12-09T00:31:11Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1216
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-09T14:14:19.352Z
---

# [Issue 1216]: [bug(py): with_generation/set_field refuse every float with |x| >= 2^53 (1e19, even 1e300), not only integers](https://github.com/vig-os/tessera/issues/1216)

## Problem
`Builder.with_generation(config=...)` raises `TypeError` for any Python `float` whose magnitude is at least 2^53. That includes values such as `1e19` and `1e300`. The message is:

> float 1e+19 exceeds ±(2^53−1) (I-JSON, RFC 7493 §2.2) … write it as a string

The rule from #886 is about **integers**: two distinct integers above 2^53 canonicalise to the same JCS number. A `float` is already an IEEE-754 double. JCS serialises it as the same double the reader parses back (RFC 8785 uses ECMAScript number-to-string), so `1e19` round-trips exactly. No two distinct doubles share a canonical form, and the seal pins the value.

## Repro (tessera 0.1.0-alpha.9, macOS arm64 wheel from #1215)
```python
import tessera, time
b = tessera.Builder("sim", "x", "d", time.strftime("%Y-%m-%dT%H:%M:%SZ"))
b.with_generation(config={"v": 1e14})   # ok
b.with_generation(config={"v": 1e19})   # TypeError: float 1e+19 exceeds ±(2^53−1)
b.with_generation(config={"v": 1e300})  # TypeError
```

## Impact
Physics configs are full of large floats, such as a p+ doping of 1e19 cm⁻³, activities in Bq, and fluences. A consumer (MorePET/sicr, which seals each step's recipe) has to stringify them. That loses their type and makes the recipe harder to query.

## Proposed fix
Reject only values that are integers on the Python side (`int`, plus `bool` if relevant) beyond ±(2^53−1). Accept any finite `float`, and serialise it with JCS's shortest round-trip form. If the Rust core can't tell a float from an integer once parsed, carry the distinction from the binding, e.g. emit `1e+19` (exponent form) for floats, which JCS keeps as a number.

## Acceptance
- `with_generation(config={"v": 1e19})` seals.
- `manifest()["generation"]["config"]["v"] == 1e19` and is a `float` on read.
- `int(2**53)` is still refused.
- The same holds for `set_field`.
