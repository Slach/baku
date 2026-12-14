//! The guide geometry, CCD certificate and Blender bridge are GPU-free.
//! Hardware-only properties live in the crate's ignored integration test.
use ba_hair_gpu::{Contact, Guide, POINTS, PointCache, Pose, SEGMENTS, swept_segment};
use tear_pbt::prelude::*;

#[test]
fn p_hair_frame_inverse() {
    property(
        r#gen::f64_range(-std::f64::consts::PI..=std::f64::consts::PI),
        |_cx, t| {
            let (s, c) = (t as f32).sin_cos();
            let pose = Pose {
                origin: [0.34, -0.23, 1.41],
                rotation: [0., 0., s, c],
                ..Pose::default()
            };
            let x = [s, c, s * c];
            let y = pose.local_point(pose.world_point(x));
            for i in 0..3 {
                prop_assert!((x[i] - y[i]).abs() < 2e-6);
            }
        },
    )
    .property_id("P-HAIR-GPU-1")
    .title("World-to-local round trip preserves moving root positions")
    .seed(0x102F_7A01)
    .check();
}

#[test]
fn p_hair_sweep() {
    property(r#gen::f64_range(0.02..=2.), |_cx, d| {
        let r = d as f32;
        let start = [[-2. * r, -2. * r, 0.], [-2. * r, 2. * r, 0.]];
        let end = [[2. * r, -2. * r, 0.], [2. * r, 2. * r, 0.]];
        prop_assert_eq!(swept_segment(start, end, [0.; 3], [0.; 3], r), Contact::Hit);
        prop_assert_eq!(swept_segment(end, start, [0.; 3], [0.; 3], r), Contact::Hit);
        prop_assert_eq!(
            swept_segment(start, end, [0., 0., 2. * r], [0., 0., 2. * r], r),
            Contact::Clear
        );
        prop_assert_eq!(
            swept_segment(start, start, [-4. * r, 0., 0.], [0.; 3], r),
            Contact::Hit
        );
    })
    .property_id("P-HAIR-GPU-2")
    .title("Between-frame crossings with clear knots and clear endpoints are caught")
    .seed(0x102F_7A02)
    .check();
}

#[test]
fn p_hair_darboux() {
    property(r#gen::f64_range(-0.9..=0.9), |_cx, angle| {
        let a = angle as f32;
        let mut g = Guide {
            roll: [a; SEGMENTS],
            points: std::array::from_fn(|i| {
                let s = i as f32;
                [(a * s).sin() * 0.009, (a * s).cos() * 0.009, -s * 0.004]
            }),
        };
        for q in g.intrinsic().unwrap() {
            let norm = q.iter().map(|v| v * v).sum::<f32>();
            prop_assert!((norm - 1.).abs() < 1e-5);
        }
        g.points[1] = g.points[0];
        prop_assert!(g.intrinsic().is_err());
    })
    .property_id("P-HAIR-GPU-3")
    .title("Curled rest frames are unit directors and reject collapsed edges")
    .seed(0x102F_7A03)
    .check();
}

#[test]
fn p_hair_pc2() {
    property(r#gen::usize_range(1..=64), |_cx, count| {
        let v = vec![[0.02, -0.1, 0.4]; count * POINTS];
        let mut w = PointCache::new(Vec::new(), count, 2).unwrap();
        prop_assert!(w.write_frame(&v[1..]).is_err());
        w.write_frame(&v).unwrap();
        prop_assert!(w.finish().is_err());
        let mut w = PointCache::new(Vec::new(), count, 1).unwrap();
        w.write_frame(&v).unwrap();
        let b = w.finish().unwrap();
        prop_assert_eq!(&b[..12], b"POINTCACHE2\0");
        prop_assert_eq!(b.len(), 32 + v.len() * 12);
        prop_assert_eq!(
            u32::from_le_bytes(b[16..20].try_into().unwrap()) as usize,
            v.len()
        );
        prop_assert_eq!(f32::from_le_bytes(b[36..40].try_into().unwrap()), -0.1);
    })
    .property_id("P-HAIR-GPU-4")
    .title("PC2 sizes are exact and an incomplete file cannot be finished")
    .seed(0x102F_7A04)
    .check();
}
