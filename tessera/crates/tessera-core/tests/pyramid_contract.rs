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
        Error::PyramidContract { reason } => assert_eq!(reason, text),
        other => panic!("expected pyramid contract refusal {text:?}, got {other}"),
    }
}
#[test]
fn refusal_cases() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/pyramid-refusals.json")).unwrap();
    for case in cases {
        eprintln!("refusal case: {}", case["name"]);
        let mut m = serde_json::to_value(slide()).unwrap();
        *m.pointer_mut(case["pointer"].as_str().unwrap()).unwrap() = case["value"].clone();
        let m = serde_json::from_value(m).unwrap();
        refused(&m, case["reason"].as_str().unwrap());
    }
    let mut m = slide();
    m.blocks.push(m.blocks[0].clone());
    refused(&m, "image levels must be unique arrays");
}
#[test]
fn supported_samples() {
    for model in ["rgb", "gray", "multichannel"] {
        let mut m = slide();
        m.metadata.insert("sample_model".into(), json!(model));
        if model != "rgb" {
            m.blocks[0].spec["dtype"] = json!("uint16");
        }
        if model == "gray" {
            m.blocks[0].spec["shape"][2] = json!(1);
            m.metadata.insert("channel_names".into(), json!(["signal"]));
        }
        check(&m).unwrap();
    }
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
#[test]
fn differing_level_dtype() {
    let mut m = pyramid();
    m.blocks[1].spec["dtype"] = json!("uint16");
    refused(
        &m,
        "level 1 dtype \"uint16\" differs from level 0 \"uint8\"",
    );
}
#[test]
fn channel_cardinality_and_duplicates() {
    for (model, names, c, reason) in [
        (
            "multichannel",
            json!(["A", "B"]),
            3,
            "level 0 channel_names count is 2, expected 3",
        ),
        (
            "multichannel",
            json!(["A", "A"]),
            2,
            "channel_names [String(\"A\"), String(\"A\")] must be distinct non-empty strings",
        ),
        (
            "gray",
            json!(["A", "B"]),
            2,
            "level 0 model channels is 2, expected 1",
        ),
    ] {
        let mut m = slide();
        m.metadata.insert("sample_model".into(), json!(model));
        m.metadata.insert("channel_names".into(), names);
        m.blocks[0].spec["shape"][2] = json!(c);
        refused(&m, reason);
    }
}

#[test]
fn impossible_definitions() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/pyramid-definitions.json")).unwrap();
    for case in cases {
        let pointer = case["pointer"].as_str().unwrap();
        let reason = case["reason"].as_str().unwrap();
        let mut v = slide().schema.unwrap();
        *v.pointer_mut(pointer).unwrap() = case["value"].clone();
        let schema: tessera_core::ProductSchema = serde_json::from_value(v.clone()).unwrap();
        for result in [
            schema.check_definition(),
            tessera_core::ProductSchema::from_value(&v).map(|_| ()),
        ] {
            match result.unwrap_err() {
                Error::PyramidContract { reason: actual } => assert_eq!(actual, reason),
                other => panic!("expected pyramid definition refusal, got {other}"),
            }
        }
    }
}
