//! Generic planar pyramid contracts (ADR-0068 step 3, part 1); no built-in product.
use serde_json::json;
use tessera_core::block::array::{resolve_level_geometry, ArraySpec, ResolvedLevelGeometry};
use tessera_core::{Error, Manifest};

fn slide() -> Manifest {
    let mut m = Manifest::new("test:pyramid", "slide", "", "2026-12-01T00:00:00Z");
    m.schema = Some(serde_json::from_str(include_str!("fixtures/pyramid-contract.json")).unwrap());
    m.metadata =
        serde_json::from_value(json!({"sample_model":"rgb","channel_names":["R","G","B"]}))
            .unwrap();
    m.generation =
        Some(serde_json::from_value(json!({"config":{"recipe":{"parameter":42}}})).unwrap());
    m.sources = serde_json::from_value(json!([{"role":"derived_from","reference":"vendor",
        "content_hash":format!("blake3:{}", "a".repeat(64))}]))
    .unwrap();
    m.blocks = serde_json::from_value(json!([{"name":"image/0","kind":"array","spec":{
        "shape":[9,7,3],"dtype":"uint8","chunks":[9,7,3],"axes":["y","x","c"],
        "spatial_axes":["y","x"],"codec":"pcodec","world_frame":{
            "affine":[0,0.5,0,4,0.25,0,0,2,0,0,-1,0],
            "unit":"um","convention":"LPS","space":"scanner"}
    }}]))
    .unwrap();
    m
}
fn check(m: &Manifest) -> tessera_core::Result<()> {
    tessera_core::schema::validate_manifest(m)
}
fn refused(m: &Manifest, text: &str) {
    match check(m).unwrap_err() {
        Error::PyramidContract { reason } => assert!(reason.contains(text), "{reason}"),
        other => panic!("expected pyramid contract refusal containing {text:?}, got {other}"),
    }
}
#[test]
fn blocks() {
    assert!(check(&slide()).is_ok());
    for name in ["image/1", "image/00", "other/0"] {
        let mut m = slide();
        m.blocks[0].name = name.parse().unwrap();
        refused(
            &m,
            if name == "image/1" {
                "contiguous"
            } else {
                "canonical numbered"
            },
        );
    }
    let mut m = slide();
    m.blocks.clear();
    refused(&m, "contiguous");
    let mut m = slide();
    m.blocks.push(m.blocks[0].clone());
    refused(&m, "unique arrays");
}
#[test]
fn samples() {
    for dtype in ["uint16", "int8", "float32", "bool"] {
        let mut m = slide();
        m.blocks[0].spec["dtype"] = json!(dtype);
        refused(&m, "samples");
    }
    for model in ["gray", "multichannel"] {
        let mut m = slide();
        m.metadata.insert("sample_model".into(), json!(model));
        if model == "gray" {
            m.blocks[0].spec["shape"][2] = json!(1);
            m.metadata.insert("channel_names".into(), json!(["signal"]));
        }
        m.blocks[0].spec["dtype"] = json!("uint16");
        assert!(check(&m).is_ok());
    }
    let mut m = slide();
    m.metadata
        .insert("channel_names".into(), json!(["B", "G", "R"]));
    refused(&m, "channel identities");
    for (key, value) in [
        ("axes", json!(["c", "y", "x"])),
        ("spatial_axes", json!(["x", "y"])),
        ("shape", json!([0, 7, 3])),
    ] {
        let mut m = slide();
        m.blocks[0].spec[key] = value;
        refused(&m, "layout");
    }
}
#[test]
fn source() {
    let mut m = slide();
    m.sources.clear();
    refused(&m, "source edge");
}
macro_rules! bad_edge {
    ($name:ident, $key:literal, $value:expr) => {
        #[test]
        fn $name() {
            let mut m = slide();
            let mut edge = serde_json::to_value(&m.sources[0]).unwrap();
            edge[$key] = $value;
            m.sources[0] = serde_json::from_value(edge).unwrap();
            refused(&m, "source edge");
        }
    };
}
bad_edge!(wrong_source_role, "role", json!("ingested_from"));
bad_edge!(empty_source_reference, "reference", json!(""));
bad_edge!(unpinned_source, "content_hash", json!(null));
bad_edge!(malformed_source_pin, "content_hash", json!("blake3:bad"));
bad_edge!(
    wrong_source_hash_kind,
    "content_hash",
    json!(format!("sha256:{}", "a".repeat(64)))
);

#[test]
fn recipe() {
    let mut m = slide();
    m.generation.as_mut().unwrap().config.remove("recipe");
    refused(&m, "non-empty recipe entry 'recipe'");
    m.generation = None;
    refused(&m, "inline generation config");
}

fn pyramid() -> Manifest {
    let mut m = slide();
    m.metadata
        .insert("sample_model".into(), json!("multichannel"));
    let base = m.blocks[0].clone();
    m.blocks = [(51, 49, 1.0, 1.0), (17, 7, 3.0, 7.0), (7, 3, 7.0, 11.0)]
        .into_iter()
        .enumerate()
        .map(|(k, (y, x, dy, dx))| {
            let mut b = base.clone();
            b.name = format!("image/{k}").parse().unwrap();
            b.spec["shape"] = json!([y, x, 3]);
            b.spec["world_frame"]["affine"][1] = json!(0.5 * dx);
            b.spec["world_frame"]["affine"][4] = json!(0.25 * dy);
            b.spec["world_frame"]["affine"][3] = json!(4.0 + k as f64);
            b.spec["world_frame"]["affine"][7] = json!(2.0 - k as f64);
            b
        })
        .collect();
    m
}
#[test]
fn stored_multilevel_geometry() {
    let m = pyramid();
    check(&m).unwrap();
    let specs: Vec<ArraySpec> = m
        .blocks
        .iter()
        .map(|b| serde_json::from_value(b.spec.clone()).unwrap())
        .collect();
    let resolved: Vec<ResolvedLevelGeometry<'_>> = resolve_level_geometry(&specs).unwrap();
    assert_eq!(
        resolved
            .iter()
            .map(|g| g.downsample_factors.clone())
            .collect::<Vec<_>>(),
        vec![vec![1.0, 1.0], vec![3.0, 7.0], vec![7.0, 11.0]]
    );
    assert_eq!(resolved[2].world_frame.affine[3], 6.0);
}
fn bad_frame(key: &str, value: &str) {
    let mut m = slide();
    m.blocks[0].spec["world_frame"][key] = json!(value);
    refused(&m, "geometry");
}
#[test]
fn frame_units() {
    bad_frame("unit", "mm");
}
#[test]
fn frame_convention() {
    bad_frame("convention", "RAS");
}
#[test]
fn frame_space() {
    bad_frame("space", "patient");
}
#[test]
fn differing_level_dtype() {
    let mut m = pyramid();
    m.blocks[1].spec["dtype"] = json!("uint16");
    refused(&m, "level dtypes must agree");
}
#[test]
fn channel_cardinality_and_duplicates() {
    for (names, c, reason) in [
        (json!(["A", "B"]), 3, "samples"),
        (json!(["A", "A"]), 2, "channel identities"),
    ] {
        let mut m = slide();
        m.metadata
            .insert("sample_model".into(), json!("multichannel"));
        m.metadata.insert("channel_names".into(), names);
        m.blocks[0].spec["shape"][2] = json!(c);
        refused(&m, reason);
    }
}

#[test]
fn empty_and_scalar_recipe_values() {
    for value in [
        json!(null),
        json!(""),
        json!(" "),
        json!([]),
        json!({}),
        json!(true),
        json!(1),
    ] {
        let mut m = slide();
        m.generation
            .as_mut()
            .unwrap()
            .config
            .insert("recipe".into(), value.clone());
        refused(
            &m,
            if value.is_boolean() || value.is_number() {
                "object, array or string"
            } else {
                "non-empty recipe entry"
            },
        );
    }
}
