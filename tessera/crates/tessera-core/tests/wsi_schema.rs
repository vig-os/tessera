//! Registered built-in slide schema (ADR-0068 step 3 part 2).
use serde_json::json;
use tessera_core::Manifest;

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
#[test]
fn registered_wsi_accepts_slide() {
    let m = slide();
    let registry = tessera_core::SchemaRegistry::builtin();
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
        assert!(
            tessera_core::SchemaRegistry::builtin()
                .validate(&m)
                .is_err(),
            "{}",
            case["name"]
        );
        assert!(check(&m).is_err(), "{}", case["name"]);
    }
}
#[test]
fn registered_wsi_samples_and_recipe() {
    let registry = tessera_core::SchemaRegistry::builtin();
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
        for value in [
            json!(null),
            json!({}),
            json!([]),
            json!(" "),
            json!(true),
            json!(42),
        ] {
            let mut m = slide();
            m.generation
                .as_mut()
                .unwrap()
                .config
                .insert(key.into(), value);
            assert!(registry.validate(&m).is_err(), "{key}");
        }
        let mut m = slide();
        m.generation.as_mut().unwrap().config.remove(key);
        assert!(registry.validate(&m).is_err(), "{key}");
    }
}
#[test]
fn registered_wsi_metadata_tiers() {
    use tessera_core::schema::Sensitivity::*;
    let registry = tessera_core::SchemaRegistry::builtin();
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
        m.metadata.insert(key.into(), value);
    }
    registry.validate(&m).unwrap();
    assert!(registry.missing_recommended(&m).is_empty());
}
