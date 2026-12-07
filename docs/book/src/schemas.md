# Product-schema reference

Every `.tsra` declares a **product** — `recon`, `listmode`, `blob`, … — and that product's schema is its
contract: which metadata fields it must carry, which it should, and which blocks play which role. The
schema is **embedded in the sealed file** (ADR-0029), so a product carries its own contract and a reader
never has to guess.

Three tiers, and the difference matters when you are writing your own data:

| tier | what happens if it is absent |
| --- | --- |
| **required** | a hard **block** — `tessera schema <file>` fails and the product is invalid |
| recommended | a non-fatal **warn** on stderr at ingest — the FAIR-completeness nudge |
| optional | nothing |

To check a file you already have, against its own embedded contract:

```console
tessera schema study.tsra          # validate: required fields + block roles
tessera schema study.tsra --json   # dump the file's embedded schema
```

The tables below are the **built-in registry** — what `tessera` knows without being told. They are
generated from `SchemaRegistry::builtin()` rather than written beside it, and
`schema_reference_matches_the_committed_copy` fails the build if the two drift. A schema cannot gain a
required field without this page gaining it in the same commit. Regenerate with:

```console
cd tessera && cargo run -q -p tessera-core --example schema_reference \
  > tests/derived-docs/schema-reference.md
```

## Numbers: 64-bit encodings and ranges

A sealed JSON number is a double, so it holds every integer only up to ±(2^53−1). That bound is the format's
(SPEC §1), and no schema can widen it. A schema says how each field meets it:

- A field of dtype `int64` or `uint64` declares `"encoding": "string"`. Its values are then decimal strings,
  by type: `"seed": "42"`, `"t_ns": "1730000000000000000"`, never `"seed": 42`. A bare `int64` field is refused
  when a product is sealed or validated against the schema.
- A numeric field may declare an inclusive `minimum` and/or `maximum`. A value outside them is refused where it
  enters, naming the field and where the value came from. `tessera ingest dicom` over a file whose KVP is 5000
  fails, before any output is written, with:

```text
dicom: (0018,0060) KVP = "5000": field 'kvp' of schema 'recon': 5000 is above its maximum 1000
```

The same check names the ingest-spec key (`product[0].metadata.kvp`), the flag (`--set kvp`, `--meta kvp`) or,
from Python's `Builder` and any other writer, `metadata.kvp` at seal. The table below shows each field's range
and encoding in the `dtype` and `range` columns.

## The built-in products

{{#include ../../../tessera/tests/derived-docs/schema-reference.md}}

## The column contract: `tables` and `arrays`

`fields` and `blocks` say which metadata a product carries and how many blocks play each role. A schema can
also say what is **inside** a block of a role (ADR-0065 §8). No built-in product declares one yet; the
draft consumer schemas of #801 (`tessera/crates/tessera-core/tests/fixtures/801-consumer-schemas/`) do.

An abridged, illustrative example:

```json
"tables": {
  "pethits": {
    "columns": [
      { "name": "event_id", "dtype": "u8", "description": "Geant4 event id", "unit": "1" },
      { "name": "n_compton", "dtype": "u2", "description": "Compton count", "unit": "1", "optional": true },
      { "name": "edep_keV", "dtype": "f4", "description": "Deposited energy", "unit": "keV", "nullable": true }
    ],
    "sequence_key": ["event_id"],
    "keys": [["event_id"]],
    "references": [
      { "columns": ["event_id"], "to": { "scope": "block", "block": "events", "columns": ["event_id"] } }
    ]
  }
},
"arrays": {
  "lyso_map": { "dtype": "float32", "rank": 2, "axes": ["y", "x"], "unit": "1" }
}
```

| key | meaning | checked by `check_table` / `check_array` |
| --- | --- | --- |
| `tables.<role>.columns` | the columns in storage order; each is a block column (`name`, `dtype`, `nullable`, `unit`, `scale`, `description`, …) | names, order, `dtype`, `nullable` |
| `optional` (on a column) | a block may leave the column out altogether; per-row "not recorded" is `nullable` instead | a present optional column must still be in its place |
| `sequence_key` | the ordered key columns the rows are sorted by | no: the row checks are #833 |
| `order` | absent: rows are in `sequence_key` order; `"producer"`: the producer's own order, with an empty `sequence_key` | no |
| `keys` | lists of column names, each unique per row | no |
| `references` | `columns` pointing at `to { scope, block, columns }`; `scope` is `"block"` or `"source(<role>)"`, anything else fails to parse; optional `note` | no: carried and sealed, checked by #780 |
| `arrays.<role>` | `dtype` (array vocabulary, e.g. `int16`), `rank`, `axes` (empty = the producer's choice), `unit` | `dtype` verbatim, `rank`, `axes` when declared |

No other column attribute is compared (`unit`, `scale`, `description`, `short_name`, `codec`, `referencing`,
`sensitivity`), nor an array's `unit`. Nor is the contract checked against itself (#844): a key naming an
undeclared column is carried as is, and a contract listing a column twice parses but refuses every block
of its role. `check_table` and `check_array` are library calls; validate and seal don't run them yet. A refusal is
`Error::Contract { product, violation }`, and the `ContractViolation` names the role and the column: an
unknown role, an undeclared, repeated, missing or misplaced column, a dtype or nullability mismatch, or an
array dtype, rank or axes mismatch.

Both maps are left out of the JSON when empty, so a schema without a contract serialises exactly as before
and every sealed file keeps its bytes. Inside a contract the same rule holds: `columns`, and an array's
`dtype` and `rank`, are always written, while every other key is left out at its default (an empty
`sequence_key`, `keys`, `references` or `axes`, absent `order`, `unit` or `note`, `optional: false`). An empty
list and an absent key therefore mean the same and seal to the same bytes. **Binaries up to 0.1.0-alpha.5 don't know these keys**: they parse
such a schema, drop the contract without a word, and validate only its `fields` and `blocks`. Their data
reads are unaffected, since each block's own spec carries its columns. A reader that refuses what it can't
honour is #830.

## Open-world products

A product name the registry does not know is **allowed** — the field stays absent from the seal and
nothing validates it. That is deliberate (ADR-0029's permissive escape hatch): a domain Tessera has never
heard of should not have to patch the registry to store its data. You lose the schema guarantees, not the
ability to seal.

### Whole-slide pyramid schema (ADR-0068)

Built-in `wsi` version `1.0.0` describes the slide pyramid only. It requires contiguous array blocks
`image/0` through `image/(N-1)`, C-order `[y,x,c]`, positive extents and explicit `spatial_axes = ["y","x"]`.
Each level stores a slide-local `um` / `LPS` / `scanner` world frame; readers use `ResolvedLevelGeometry`
with those stored frames, including anisotropic factors and source translations, rather than assuming `2^k`.
Dtype and channel count are constant across levels. Required metadata `sample_model` selects `rgb`
(`uint8`, three channels named `R,G,B`), `gray` (`uint8` or `uint16`, one named channel), or `multichannel`
(`uint8` or `uint16`, distinct non-empty channel names matching c). No colour interpretation is inferred.

A `derived_from` source edge needs a non-empty lineage reference and canonical lowercase `blake3:` seal pin.
Generation config requires non-empty object, array or string entries `ingest_decoder`, `upstream_conversion`
and `level_mapping`; numeric and boolean placeholders fail validation. These are structural requirements:
parent blob verification and conversion-fact validation belong to #1078. No OME-Zarr ingest route is added here.
Scanner metadata tiers and recommendations appear in the generated reference; unknown vendor fields remain
unclassified, without a public declaration. Cells, polygons and embeddings belong to consumer schemas.
The deliberate new `wsi` digest golden pins serialized schema identity; existing schema and corpus pins stay unchanged.
