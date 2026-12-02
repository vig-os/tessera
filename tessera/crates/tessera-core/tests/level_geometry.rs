use tessera_core::block::array::{resolve_level_geometry, ArraySpec, WorldFrame};

fn volume() -> ArraySpec {
    let mut spec = ArraySpec::new(vec![63, 61, 59], "uint8");
    spec.world_frame = Some(WorldFrame {
        affine: [2., 0., 0., 11., 0., 3., 0., 13., 0., 0., 4., 17.],
        convention: "LPS".into(),
        unit: "mm".into(),
        space: "patient".into(),
    });
    spec
}

#[test]
fn generated_frames_are_resolved_once() {
    let base = volume();
    let mut level = base.clone();
    level.shape = vec![31, 30, 29];
    level.world_frame = Some(base.world_frame.as_ref().unwrap().at_level(1));
    let specs = [base, level];
    let resolved = resolve_level_geometry(&specs).unwrap();
    assert_eq!(
        resolved[1].world_frame,
        specs[1].world_frame.as_ref().unwrap()
    );
    assert_eq!(resolved[1].downsample_factors, vec![2., 2., 2.]);
    assert_eq!(
        resolved[1].world_frame.voxel_to_world([0.; 3]),
        [12., 14.5, 19.]
    );
}

fn planar() -> Vec<ArraySpec> {
    let mut base = volume();
    base.shape = vec![70, 70, 3];
    base.axes = vec!["y".into(), "x".into(), "c".into()];
    base.spatial_axes = Some(vec!["y".into(), "x".into()]);
    let wf = base.world_frame.as_mut().unwrap();
    wf.unit = "um".into();
    wf.space = "scanner".into();
    wf.affine = [0., 0.5, 0., 11., 0.25, 0., 0., 13., 0., 0., -1., 0.];
    let mut level = base.clone();
    level.shape = vec![23, 10, 3];
    level.world_frame.as_mut().unwrap().affine =
        [0., 3.5, 0., 101., 0.75, 0., 0., -27., 0., 0., -1., 0.];
    vec![base, level]
}

#[test]
fn imported_anisotropic_frames_preserve_source_translations() {
    let specs = planar();
    let before = serde_json::to_vec(&specs).unwrap();
    let resolved = resolve_level_geometry(&specs).unwrap();
    assert_eq!(resolved[1].downsample_factors, vec![3., 7.]);
    assert_eq!(resolved[1].spatial_axes, vec![0, 1]);
    assert_eq!(
        resolved[1].world_frame,
        specs[1].world_frame.as_ref().unwrap()
    );
    assert_eq!(
        specs[1].index_to_world(&[2., 4., 0.]).unwrap(),
        Some([115., -25.5, 0.])
    );
    assert_eq!(
        specs[1].index_to_world(&[2., 4., 2.]).unwrap(),
        Some([115., -25.5, 0.])
    );
    assert_eq!(before, serde_json::to_vec(&specs).unwrap());
}

#[test]
fn fractional_factors_and_nontrailing_binding() {
    let mut specs = planar();
    for spec in &mut specs {
        spec.axes.swap(0, 2);
        spec.shape.swap(0, 2);
    }
    specs[1].world_frame.as_mut().unwrap().affine[4] = 0.375;
    let resolved = resolve_level_geometry(&specs).unwrap();
    assert_eq!(resolved[1].spatial_axes, vec![2, 1]);
    assert_eq!(resolved[1].downsample_factors, vec![1.5, 7.]);
}

#[test]
fn invalid_level_geometry_is_typed() {
    let mut cases = vec![(vec![], 0, "at least one level is required")];
    for mutation in 0..15 {
        let mut specs = planar();
        match mutation {
            0 => specs[1].world_frame = None,
            1 => specs[1].world_frame.as_mut().unwrap().unit = "mm".into(),
            2 => specs[1].shape[0] = 71,
            3 => specs[1].shape[2] = 4,
            4 => specs[1].world_frame = specs[0].world_frame.clone(),
            5 => specs[1].world_frame.as_mut().unwrap().affine[4] = 0.125,
            6 => specs[1].world_frame.as_mut().unwrap().affine[3] = f64::NAN,
            7 => specs[1].shape[0] = 0,
            8 => specs[1].axes.swap(0, 1),
            9 => {
                let mut third = specs[1].clone();
                third.world_frame.as_mut().unwrap().affine[4] = 0.5;
                specs.push(third);
            }
            10 => specs[1].world_frame.as_mut().unwrap().space = "patient".into(),
            11 => specs[1].world_frame.as_mut().unwrap().convention = "RAS".into(),
            12 => specs[1].spatial_axes = Some(vec!["x".into(), "y".into()]),
            13 => specs[1].world_frame.as_mut().unwrap().affine[1] = f64::INFINITY,
            14 => {
                specs = vec![volume()];
                specs[0].world_frame.as_mut().unwrap().affine[10] = 0.;
            }
            _ => unreachable!(),
        }
        let reason = match mutation {
            0 => "invalid spatial binding: world_frame is required",
            1 | 10 | 11 => "convention, unit and space must match level 0",
            2 | 3 => "dimensions cannot grow; non-spatial extents must stay constant",
            4 | 9 => "factors must not decrease and at least one must increase",
            5 => "downsample factors must be finite and >= 1",
            6 | 13 => "invalid spatial binding: affine must be finite and non-degenerate",
            7 => "positive dimensions and finite, invertible geometry are required",
            8 | 12 => "axes and spatial binding must match level 0",
            14 => "degenerate world_frame: an axis has zero spacing",
            _ => unreachable!(),
        };
        let level = match mutation {
            9 => 2,
            14 => 0,
            _ => 1,
        };
        cases.push((specs, level, reason));
    }
    for (specs, level, reason) in cases {
        assert_refusal(&specs, level, reason);
    }
}

fn assert_refusal(specs: &[ArraySpec], expected_level: usize, expected_reason: &str) {
    let error = resolve_level_geometry(specs).unwrap_err();
    assert_eq!(
        error.failure_class(),
        tessera_core::error::FailureClass::Other
    );
    match error {
        tessera_core::Error::LevelGeometry { level, reason } => {
            assert_eq!(level, expected_level, "{reason}");
            assert!(
                reason.contains(expected_reason),
                "expected {expected_reason:?}, got {reason:?}"
            );
        }
        other => panic!("expected LevelGeometry, got {other}"),
    }
}

#[test]
fn channel_extent_cannot_shrink() {
    let mut specs = planar();
    specs[1].shape[2] = 1;
    assert_refusal(
        &specs,
        1,
        "dimensions cannot grow; non-spatial extents must stay constant",
    );
}

#[test]
fn unbound_volume_rejects_dependent_columns() {
    let mut spec = volume();
    let a = &mut spec.world_frame.as_mut().unwrap().affine;
    // Non-zero columns [2,0,0] and [4,0,0] are parallel; the legacy validator accepts them.
    a[1] = 4.;
    a[5] = 0.;
    spec.validate().unwrap();
    assert_refusal(
        &[spec],
        0,
        "positive dimensions and finite, invertible geometry are required",
    );
}
