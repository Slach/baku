//! No silent CPU fallback. Run explicitly under `ba gpu run`.
use ba_hair_gpu::{Contact, Guide, POINTS, Pose, SEGMENTS, Settings, Solver, swept_segment};
use glam::Vec3;
#[test]
#[ignore = "needs GPU: a hardware Vulkan, Metal or DX12 adapter"]
fn moving_rods_are_bounded_and_replay_on_the_selected_backend() {
    let backend = if cfg!(target_os = "macos") {
        wgpu::Backends::METAL
    } else if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::VULKAN
    };
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backend;
    let inst = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        ..Default::default()
    }))
    .unwrap();
    let info = adapter.get_info();
    assert_ne!(info.device_type, wgpu::DeviceType::Cpu);
    eprintln!("{} {:?}", info.name, info.backend);
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let guides: Vec<_> = (0..257)
        .map(|i| Guide {
            points: std::array::from_fn(|j| {
                let u = j as f32 / SEGMENTS as f32;
                let a = i as f32 * 2.4;
                [
                    a.sin() * (0.008 + u * 0.035),
                    0.14 + 0.018 * (a + 6. * u).cos() * u,
                    -0.31 * u,
                ]
            }),
            roll: [0.07; SEGMENTS],
        })
        .collect();
    let initial = Pose {
        spheres: vec![[0., 0.04, -0.22, 0.071]],
        ..Default::default()
    };
    let options = Settings {
        margin: 0.012,
        bend: 0.000026,
        ..Default::default()
    };
    let run = || {
        let mut solver = Solver::new(&device, &queue, &guides, &initial, options).unwrap();
        let mut prev = None;
        let mut centers = [0., 0.04, -0.22];
        let mut trace = vec![];
        for f in 0..24 {
            let t = f as f32 / 23.;
            let x = 0.04 * (t * 3.2).sin();
            let pose = Pose {
                origin: [x, 0., 0.],
                wind: [2., -4., 0.],
                spheres: vec![[x, 0.04 + 0.03 * t, -0.22, 0.071]],
                ..Default::default()
            };
            let frame = solver.advance(&pose).unwrap();
            let next_center = [x, 0.04 + 0.03 * t, -0.22];
            let xyz = |v: [f32; 4]| [v[0], v[1], v[2]];
            for (g, (guide, curve)) in guides
                .iter()
                .zip(frame.vertices.as_chunks::<POINTS>().0.iter())
                .enumerate()
            {
                let expected = Vec3::from(pose.world_point(guide.points[0]));
                assert!(expected.distance(Vec3::from(xyz(curve[0]))) < 1e-6);
                for (i, (a, b)) in guide.points.windows(2).zip(curve.windows(2)).enumerate() {
                    let rest = Vec3::from(a[0]).distance(Vec3::from(a[1]));
                    let actual = Vec3::from(xyz(b[0])).distance(Vec3::from(xyz(b[1])));
                    assert!((actual / rest - 1.).abs() < 0.001);
                    assert_eq!(b[1][3], 0.);
                    if let Some(ref old) = prev {
                        let old: &Vec<[f32; 4]> = old;
                        let j = g * POINTS + i;
                        let status = swept_segment(
                            [xyz(old[j]), xyz(old[j + 1])],
                            [xyz(b[0]), xyz(b[1])],
                            centers,
                            next_center,
                            0.071,
                        );
                        assert_eq!(status, Contact::Clear);
                    }
                }
            }
            centers = next_center;
            trace.push(*frame.vertices.last().unwrap());
            prev = Some(frame.vertices);
        }
        assert!(trace.windows(2).any(|w| w[0] != w[1]));
        trace
    };
    assert_eq!(run(), run());
}
