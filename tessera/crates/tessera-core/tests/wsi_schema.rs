//! Registered built-in slide schema (ADR-0068 step 3 part 2).
use serde_json::json;
use tessera_core::{Error, Manifest, SchemaRegistry};

fn slide() -> Manifest {
    let mut m = Manifest::new("wsi", "slide", "", "2026-12-01T00:00:00Z");
    m.metadata =
        serde_json::from_value(json!({"sample_model":"rgb","channel_names":["R","G","B"]}))
            .unwrap();
    m.generation =
        Some(serde_json::from_value(json!({"config":{"ingest_decoder":{"name":"test"},"upstream_conversion":{"version":"test"},"level_mapping":[{"source":"0","destination":"image/0"}]}})).unwrap());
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
fn refused(m: &Manifest, reason: &str) {
    for result in [SchemaRegistry::builtin().validate(m), check(m)] {
        match result.unwrap_err() {
            Error::PyramidContract { reason: actual } => assert_eq!(actual, reason),
            other => panic!("expected pyramid refusal {reason:?}, got {other}"),
        }
    }
}
#[test]
fn registered_wsi_accepts_slide() {
    let m = slide();
    let registry = SchemaRegistry::builtin();
    assert_eq!(registry.get("wsi").unwrap().version, "1.0.0");
    registry.validate(&m).unwrap();
    check(&m).unwrap();
}
#[test]
fn registered_wsi_refuses_invalid_contracts() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/pyramid-refusals.json")).unwrap();
    for case in cases {
        let mut value = serde_json::to_value(slide()).unwrap();
        *value
            .pointer_mut(
                case["pointer"]
                    .as_str()
                    .unwrap()
                    .replace("/recipe", "/ingest_decoder")
                    .as_str(),
            )
            .unwrap() = case["value"].clone();
        let m = serde_json::from_value(value).unwrap();
        refused(
            &m,
            &case["reason"]
                .as_str()
                .unwrap()
                .replace("'recipe'", "'ingest_decoder'"),
        );
    }
}
#[test]
fn registered_wsi_samples_and_recipe() {
    let registry = SchemaRegistry::builtin();
    assert!(registry.get("wsi").is_some());
    for (model, channels, names) in [
        ("rgb", 3, json!(["R", "G", "B"])),
        ("gray", 1, json!(["signal"])),
        ("multichannel", 2, json!(["A", "B"])),
    ] {
        for dtype in ["uint8", "uint16"] {
            let mut m = slide();
            m.metadata.insert("sample_model".into(), json!(model));
            m.metadata.insert("channel_names".into(), names.clone());
            m.blocks[0].spec["shape"][2] = json!(channels);
            m.blocks[0].spec["chunks"][2] = json!(channels);
            m.blocks[0].spec["dtype"] = json!(dtype);
            assert_eq!(
                registry.validate(&m).is_ok(),
                model != "rgb" || dtype == "uint8"
            );
        }
    }
    for key in ["ingest_decoder", "upstream_conversion", "level_mapping"] {
        for value in json!([null, {}, [], " ", true, 42]).as_array().unwrap() {
            let mut m = slide();
            m.generation
                .as_mut()
                .unwrap()
                .config
                .insert(key.into(), value.clone());
            let reason = if value.is_boolean() || value.is_number() {
                format!("recipe entry '{key}' must be an object, array or string")
            } else {
                format!("non-empty recipe entry '{key}' is required")
            };
            refused(&m, &reason);
        }
        let mut m = slide();
        m.generation.as_mut().unwrap().config.remove(key);
        refused(&m, &format!("non-empty recipe entry '{key}' is required"));
    }
}
#[test]
fn registered_wsi_metadata_tiers() {
    use tessera_core::schema::Sensitivity::*;
    let registry = SchemaRegistry::builtin();
    let schema = registry.get("wsi").unwrap();
    for (id, sensitivity, recommended, inherit) in [
        ("scanner_manufacturer", Public, true, true),
        ("scanner_model", Public, true, true),
        ("objective_power", Public, true, false),
        ("scanner_serial", Coded, false, true),
        ("acquired_at", Sensitive, false, true),
        ("slide_id", Identifying, false, true),
    ] {
        let field = schema.field(id).unwrap();
        assert_eq!(
            (field.sensitivity, field.recommended, field.inherit),
            (sensitivity, recommended, inherit)
        );
        assert!(!field.required && field.default.is_none());
    }
    assert!(schema.field("vendor_free_text").is_none());
    assert_eq!(registry.missing_recommended(&slide()).len(), 3);
    let mut m = slide();
    for (key, value) in [
        ("scanner_manufacturer", json!("maker")),
        ("scanner_model", json!("model")),
        ("objective_power", json!(40)),
    ] {
        m.metadata.insert(key.into(), value.clone());
    }
    registry.validate(&m).unwrap();
    assert!(registry.missing_recommended(&m).is_empty());
}
#[test]
fn registered_wsi_sample_refusals() {
    for model in ["gray", "multichannel"] {
        let mut m = slide();
        m.metadata.insert("sample_model".into(), json!(model));
        m.metadata.insert("channel_names".into(), json!(["signal"]));
        m.blocks[0].spec["shape"][2] = json!(1);
        m.blocks[0].spec["chunks"][2] = json!(1);
        for dtype in ["int16", "float32"] {
            m.blocks[0].spec["dtype"] = json!(dtype);
            refused(
                &m,
                &format!("level 0 dtype {dtype:?} is not allowed: [\"uint8\", \"uint16\"]"),
            );
        }
    }
    let samples: Vec<(String, serde_json::Value, String)> =
        serde_json::from_value(cases("samples")).unwrap();
    for (model, names, reason) in samples {
        let mut m = slide();
        m.metadata.insert("sample_model".into(), json!(model));
        m.metadata.insert("channel_names".into(), names);
        m.blocks[0].spec["shape"][2] = json!(2);
        m.blocks[0].spec["chunks"][2] = json!(2);
        refused(&m, &reason);
    }
}
fn pyramid() -> Manifest {
    let mut m = slide();
    m.metadata
        .insert("sample_model".into(), json!("multichannel"));
    let base = m.blocks[0].clone();
    m.blocks = [(9, 7, 1.0, 1.0), (3, 2, 3.0, 7.0), (1, 1, 7.0, 11.0)]
        .into_iter()
        .enumerate()
        .map(|(k, (y, x, dy, dx))| {
            let mut b = base.clone();
            b.name = format!("image/{k}").parse().unwrap();
            b.spec["shape"] = json!([y, x, 3]);
            b.spec["chunks"] = json!([y, x, 3]);
            b.spec["world_frame"]["affine"][1] = json!(0.5 * dx);
            b.spec["world_frame"]["affine"][4] = json!(0.25 * dy);
            b.spec["world_frame"]["affine"][3] = json!(4.0 + k as f64);
            b
        })
        .collect();
    m
}
#[test]
fn registered_wsi_multilevel() {
    let m = pyramid();
    SchemaRegistry::builtin().validate(&m).unwrap();
    check(&m).unwrap();
    let mut duplicate = m.clone();
    duplicate.blocks.push(duplicate.blocks[1].clone());
    refused(&duplicate, "image levels must be unique arrays");
    let mut dtype = m.clone();
    dtype.blocks[1].spec["dtype"] = json!("uint16");
    refused(
        &dtype,
        "level 1 dtype \"uint16\" differs from level 0 \"uint8\"",
    );
    let levels: Vec<(String, serde_json::Value, usize, String)> =
        serde_json::from_value(cases("levels")).unwrap();
    for (pointer, value, level, reason) in levels {
        let mut value_m = serde_json::to_value(&m).unwrap();
        *value_m.pointer_mut(&pointer).unwrap() = value;
        let changed = serde_json::from_value(value_m).unwrap();
        for result in [
            SchemaRegistry::builtin().validate(&changed),
            check(&changed),
        ] {
            match result.unwrap_err() {
                Error::LevelGeometry {
                    level: actual,
                    reason: actual_reason,
                } => {
                    assert_eq!((actual, actual_reason.as_str()), (level, reason.as_str()));
                }
                other => panic!("expected level {level} geometry refusal {reason:?}, got {other}"),
            }
        }
    }
}
fn cases(key: &str) -> serde_json::Value {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/wsi-refusals.json")).unwrap();
    cases[key].clone()
}
