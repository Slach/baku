use ba_hair_gpu::{Contact, Guide, PointCache, Pose, SEGMENTS, Settings, swept_segment};
use glam::{Quat, Vec3};

#[test]
fn intrinsic_rest_reconstructs_inflections_and_reversals() {
    // Nonzero roll, a straight section and an antiparallel edge.
    let mut p = [0., 0., 0.];
    let g = Guide {
        points: std::array::from_fn(|i| {
            let d = match i % 4 {
                1 => Vec3::X,
                2 => -Vec3::X,
                3 => Vec3::Y,
                _ => Vec3::Z,
            };
            p = (Vec3::from(p) + d * 0.01).to_array();
            p
        }),
        roll: [0.19; SEGMENTS],
    };
    let mut q = Quat::IDENTITY;
    for (edge, delta) in g.points.windows(2).zip(g.intrinsic().unwrap()) {
        q = (q * Quat::from_array(delta)).normalize();
        let tangent = (Vec3::from(edge[1]) - Vec3::from(edge[0])).normalize();
        assert!((q * Vec3::Z).distance(tangent) < 1e-5);
    }
}

#[test]
fn rejects_invalid_parameters_and_does_not_emit_an_invalid_header() {
    let clock = Settings {
        fps: f32::NAN,
        ..Default::default()
    };
    assert!(clock.validate().is_err());
    let pose = Pose {
        rotation: [0.; 4],
        ..Default::default()
    };
    assert!(pose.validate().is_err());
    let mut bytes = vec![];
    assert!(PointCache::new(&mut bytes, 0, 24).is_err());
    assert!(bytes.is_empty());
}

#[test]
fn clear_endpoints_can_hide_a_swept_segment_intersection() {
    let a = [[-1., -1., 0.], [-1., 1., 0.]];
    let b = [[1., -1., 0.], [1., 1., 0.]];
    let c = [0.11, 0., 0.];
    assert_eq!(swept_segment(a, b, c, c, 0.02), Contact::Hit);
    assert_eq!(swept_segment(a, b, c, c, f32::NAN), Contact::Unresolved);
    assert_eq!(swept_segment(a, a, c, c, 0.02), Contact::Clear);
}
