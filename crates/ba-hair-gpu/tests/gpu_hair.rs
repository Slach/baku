//! Run with `ba gpu run -- cargo test --release -p ba-hair-gpu --test gpu_hair -- --ignored --nocapture`.
//! No software fallback and no CPU-equation substitute for a readback.
use ba_hair_gpu::{
    Binding, Contact, Fibre, Frame, Plane, Pose, Rod, Settings, Solver, Surface, reference,
    swept_segment,
};
use glam::{Quat, Vec3};
type Gpu = (wgpu::Device, wgpu::Queue);

fn gpu() -> Gpu {
    let backend = if cfg!(target_os = "macos") {
        wgpu::Backends::METAL
    } else if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::VULKAN
    };
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backend;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        ..Default::default()
    }))
    .unwrap();
    let info = adapter.get_info();
    assert_ne!(info.device_type, wgpu::DeviceType::Cpu);
    eprintln!("hardware: {} {:?}", info.name, info.backend);
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap()
}
fn setup(a: &Gpu, rods: &[Rod], pose: &Pose, settings: Settings) -> Solver {
    Solver::new_rods(&a.0, &a.1, rods, pose, settings, None, None).unwrap()
}
fn natural() -> Settings {
    Settings {
        air_density: 0.,
        viscosity: 5.,
        iterations: 7,
        substeps: 10,
        ..Settings::default()
    }
}
fn rod(n: usize, d: Vec3, l: f32) -> Rod {
    Rod::straight(
        (0..=n)
            .map(|i| (d * (l * i as f32 / n as f32)).to_array())
            .collect(),
    )
}
fn at(p: &[[f32; 3]], mut t: f32) -> Vec3 {
    for pair in p.windows(2) {
        let a = Vec3::from(pair[0]);
        let b = Vec3::from(pair[1]);
        let d = a.distance(b);
        if t <= d {
            return a.lerp(b, t / d);
        }
        t -= d;
    }
    panic!("insufficient arc")
}
fn angle(p: &[[f32; 3]], s: f32) -> f32 {
    let d = at(p, s + 0.005) - at(p, s - 0.005);
    d.truncate().length().atan2(-d.z).to_degrees()
}
fn hold(s: &mut Solver, p: &Pose, t: usize) -> Frame {
    for _ in 1..t {
        s.advance(p).unwrap();
    }
    s.advance(p).unwrap()
}
fn gravity_and_permutation(gpu: &Gpu) {
    let pose = Pose::default();
    let mut rows = vec![rod(32, Vec3::X, 0.32); 22];
    for x in [
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::new(0.04, 0., 0.9992).normalize(),
    ] {
        for l in [0.25, 0.32, 0.45] {
            rows.push(rod(32, x, l));
        }
    }
    let mut run = setup(gpu, &rows, &pose, natural());
    let mut x = hold(&mut run, &pose, 215);
    let first = x.relative.clone();
    let mut max: f32 = 0.;
    for _ in 0..12 {
        let y = run.advance(&pose).unwrap();
        for (a, b) in x.relative.iter().zip(&y.relative) {
            max = max.max(Vec3::from(*a).distance(Vec3::from(*b)) * 24.);
        }
        x = y;
    }
    for (i, (points, guide)) in x.relative.as_chunks::<33>().0.iter().zip(&rows).enumerate() {
        let p = Vec3::from(points[32]);
        let l = guide.lengths().iter().sum::<f64>() as f32;
        let drift = p.distance(Vec3::from(first[i * 33 + 32]));
        assert!(
            angle(points, 0.03) < 10.
                && -p.z >= l * 0.95
                && p.truncate().length() <= 0.1 * l
                && drift < 0.0005,
            "hang {i}, {p:?} drift {drift}"
        );
    }
    assert!(max < 0.001, "velocity {max}");
    assert_eq!(&x.relative[..33], &x.relative[21 * 33..22 * 33]);
    let weight = 0.32 * 9.81 * Fibre::default().mass_per_metre() as f32;
    assert!((x.reactions[0][2] / weight - 1.).abs() < 0.01);
    eprintln!(
        "P5/P10: {} rods, θ30 {:.5}°, peak final half-second {:.5} mm/s",
        rows.len(),
        angle(&x.relative, 0.03),
        1000. * max
    );
    let g = rod(32, Vec3::X, 0.32);
    let inert = Settings {
        gravity: [0.; 3],
        viscosity: 0.,
        ..natural()
    };
    let mut reset = setup(gpu, &[g], &pose, inert);
    let clear = hold(&mut reset, &pose, 12);
    assert!(Vec3::from(clear.relative[32]).distance(Vec3::X * 0.32) < 1e-5);
}
fn tie(gpu: &Gpu) {
    let mut g = Rod::straight(
        (0..=64)
            .map(|i| {
                [
                    0.,
                    0.,
                    -if i <= 15 {
                        i as f32 * 0.002
                    } else {
                        0.03 + 0.27 * (i - 15) as f32 / 49.
                    },
                ]
            })
            .collect(),
    );
    let a = 65f32.to_radians();
    g.binding = Binding::Hinge {
        axis: [0., a.sin(), -a.cos()],
        stiffness: Fibre::default().hinge(0.3) as f32,
    };
    let mut hard = g.clone();
    hard.binding = Binding::Clamp { axis: [0., 1., 0.] };
    let p = Pose::default();
    let s = Settings {
        substeps: 18,
        iterations: 20,
        ..natural()
    };
    let mut solver = setup(gpu, &[g, hard], &p, s);
    let x = hold(&mut solver, &p, 110);
    let z = [
        angle(&x.relative, 0.01),
        angle(&x.relative, 0.02),
        angle(&x.relative, 0.03),
    ];
    let v = at(&x.relative, 0.03);
    let clamped = angle(&x.relative[65..], 0.03);
    eprintln!("P6: tie θ10/20/30 {z:?}; displacement {v:?}; clamp {clamped}°");
    for (a, b) in z.into_iter().zip([12.47, 6.71, 3.65]) {
        assert!((a - b).abs() < 2.);
    }
    assert!(
        (v.y - 0.00546).abs() <= 0.0015
            && (-v.z - 0.02936).abs() <= 0.0015
            && (clamped - 14.79).abs() < 2.
    );
}
fn beam(gpu: &Gpu) {
    let p = Pose::default();
    let mut g = rod(32, Vec3::X, 0.10);
    g.binding = Binding::Clamp {
        axis: Vec3::X.to_array(),
    };
    for (size, factor) in [(1., 1.), (1., 2.), (2., 1.)] {
        let mut s = Settings {
            gravity: [0.; 3],
            tip_force: [0., 0., -1.06073e-8 * factor],
            ..natural()
        };
        s.fibre.diameter *= size;
        let mut solver = setup(gpu, std::slice::from_ref(&g), &p, s);
        let x = hold(&mut solver, &p, 106);
        let y = -x.relative[32][2];
        let slope = -(x.relative[32][2] - x.relative[31][2]) * 320.;
        let reference = reference::settle(
            &[0.001; 100],
            s.fibre,
            0.,
            0.,
            g.binding,
            [-s.tip_force[2] as f64, 0.],
        )
        .unwrap();
        eprintln!(
            "P7: relative diameter {size}, F×{factor}, deflection {} mm, slope {slope}, reaction {:?}",
            y * 1000.,
            x.reactions[0]
        );
        assert!((y / reference.tip[0] as f32 - 1.).abs() < 0.03);
        assert!((slope / reference.angles[99] as f32 - 1.).abs() < 0.03);
        assert!((x.reactions[0][2] / -s.tip_force[2] - 1.).abs() < 0.01);
    }
}
fn twist(gpu: &Gpu) {
    let p = Pose::default();
    let mut g = rod(32, Vec3::NEG_Z, 0.1);
    g.binding = Binding::Clamp {
        axis: [0., 0., -1.],
    };
    for turns in [1. / 12., 2.45, -2.45] {
        let angle = turns * std::f64::consts::TAU;
        let s = Settings {
            end_torque: angle * Fibre::default().gj() / 0.1,
            gravity: [0.; 3],
            ..natural()
        };
        let mut solver = setup(gpu, std::slice::from_ref(&g), &p, s);
        let x = hold(&mut solver, &p, 10);
        let basis = x.transforms(std::slice::from_ref(&g), &p).unwrap();
        assert!((x.vertices[32][3] - angle as f32).abs() < 1e-5);
        assert!(
            basis
                .iter()
                .all(|&v| (Vec3::from(v).length() - 1.).abs() < 1e-5)
        );
        assert!((x.relative[32][2] + 0.1).abs() < 1e-6);
        let expected = Quat::from_rotation_z(-angle as f32) * Vec3::X;
        assert!(expected.distance(Vec3::from(basis[93])) < 1e-5);
    }
}
fn resolution(gpu: &Gpu) {
    let p = Pose::default();
    let mut tip = None;
    for (n, fps, substeps, iters) in [
        (16, 24, 10, 7),
        (32, 30, 8, 7),
        (64, 60, 4, 7),
        (128, 60, 8, 14),
    ] {
        let s = Settings {
            fps: fps as f32,
            substeps,
            iterations: iters,
            ..natural()
        };
        let mut solver = setup(
            gpu,
            &[rod(n, Vec3::new(0.05, 0., -1.).normalize(), 0.30)],
            &p,
            s,
        );
        let x = hold(&mut solver, &p, fps * 4);
        let last = Vec3::from(x.relative[n]);
        if let Some(prev) = tip {
            assert!(last.distance(prev) < 0.002);
        }
        tip = Some(last);
        assert!(angle(&x.relative, 0.03) < 2.);
        eprintln!("P9: n={n} {fps} fps × {substeps}, tip={last:?}");
    }
}
fn transfer(gpu: &Gpu) {
    let p = Pose::default();
    let g = rod(32, Vec3::NEG_Z, 0.32);
    let a = Settings {
        viscosity: 0.,
        gravity: [0.; 3],
        ..natural()
    };
    let mut off = setup(gpu, std::slice::from_ref(&g), &p, a);
    let mut grid = setup(
        gpu,
        std::slice::from_ref(&g),
        &p,
        Settings {
            coupling: 11.,
            pressure: 8.,
            ..a
        },
    );
    for i in 0..20 {
        let m = Pose {
            origin: [(i as f32 * 0.4).sin() * 0.01, 0., 0.],
            ..p.clone()
        };
        let x = off.advance(&m).unwrap();
        let y = grid.advance(&m).unwrap();
        assert!(
            x.relative
                .iter()
                .zip(y.relative)
                .all(|(&p, q)| Vec3::from(p).distance(Vec3::from(q)) < 0.0001)
        );
    }
    let mut free = g.clone();
    free.velocity = [0.33, 0., 0.];
    let mut run = setup(gpu, &[free], &p, a);
    for j in 1..=12 {
        let m = Pose {
            origin: [j as f32 * 0.33 / 24., 0., 0.],
            wind: [0.33, 0., 0.],
            ..p.clone()
        };
        let frame = run.advance(&m).unwrap();
        assert!(frame.relative[32][0].abs() < 0.0001, "inertial frame {j}");
    }
}
fn collision(gpu: &Gpu) {
    let r = rod(32, Vec3::X, 0.64);
    let p = Pose {
        origin: [-0.01, 0., 0.],
        spheres: vec![[0., -0.012, 0., 0.003]],
        ..Default::default()
    };
    let s = Settings {
        gravity: [0.; 3],
        margin: 0.,
        substeps: 1,
        ..natural()
    };
    let mut solver = setup(gpu, std::slice::from_ref(&r), &p, s);
    let mut crossing = p.clone();
    crossing.spheres[0][1] = 0.012;
    assert!(
        solver.advance(&crossing).is_err(),
        "interior impact silently accepted"
    );
    assert!(solver.advance(&p).is_err(), "failed state reused");
    let inside = Pose {
        spheres: vec![[0., 0., 0., 0.08]],
        origin: [0.085, 0., 0.],
        ..Default::default()
    };
    assert!(
        Solver::new_rods(
            &gpu.0,
            &gpu.1,
            &[r],
            &inside,
            Settings { margin: 0.016, ..s },
            None,
            None
        )
        .is_err()
    );
    let mut last = [[-0.05, -0.02, 0.], [-0.05, 0.02, 0.]];
    let base = last;
    for j in 1..=60 {
        let q = Quat::from_rotation_z(j as f32 * std::f32::consts::PI / 60.);
        let now = base.map(|x| (q * Vec3::from(x)).to_array());
        assert_eq!(
            swept_segment(last, now, [0.; 3], [0.; 3], 0.01),
            Contact::Clear
        );
        last = now;
    }
}
fn friction(gpu: &Gpu) {
    let p = Pose::default();
    let r = rod(32, Vec3::X, 0.3);
    let plane = Plane {
        normal: Vec3::Z.to_array(),
        height: 0.,
        velocity: [0.; 3],
    };
    for deg in [15f32, 20.] {
        let (sn, cs) = deg.to_radians().sin_cos();
        let s = Settings {
            gravity: [0., 9.81 * sn, -9.81 * cs],
            viscosity: 0.,
            margin: 0.,
            ..natural()
        };
        let mut solver = Solver::new_rods(
            &gpu.0,
            &gpu.1,
            std::slice::from_ref(&r),
            &p,
            s,
            Some(plane),
            None,
        )
        .unwrap();
        let x = solver.advance(&p).unwrap();
        assert!(x.diagnostics.contacts > 0);
        let y = x.relative[32][1];
        let a = y * 2. * 24. * 24. / 1.1;
        eprintln!(
            "P13: {deg}°, inferred acceleration {a}, contacts {}",
            x.diagnostics.contacts
        );
        if deg < 17. {
            assert!(y.abs() < 1e-6)
        } else {
            assert!((a / (9.81 * (sn - 0.20 * cs)) - 1.).abs() < 0.05)
        }
    }
}
fn shoulder(gpu: &Gpu) {
    let mut surf = Surface::new(-0.35, -0.45, 0.005, 145, 120).unwrap();
    for xy in [
        [[-0.35, 0., -0.20], [0.35, 0., -0.20], [0.35, 0., -0.09]],
        [[-0.35, 0., -0.20], [0.35, 0., -0.09], [-0.35, 0., -0.09]],
    ] {
        surf.stamp(xy.map(Vec3::from), [Vec3::ZERO; 3]);
    }
    let rods: Vec<_> = (0..40)
        .map(|i| {
            let mut g = rod(32, Vec3::NEG_Z, 0.32);
            for p in &mut g.points {
                p[0] = (i as f32 - 20.) * 0.004;
                p[1] = 0.002;
            }
            g
        })
        .collect();
    let p = Pose::default();
    let s = Settings {
        gravity: [0., -0.2, -9.81],
        margin: 0.002,
        ..natural()
    };
    let mut solver = Solver::new_rods(&gpu.0, &gpu.1, &rods, &p, s, None, Some(&surf)).unwrap();
    for _ in 0..36 {
        let x = solver.advance_with_surface(&p, Some(&surf)).unwrap();
        assert!(x.diagnostics.contacts >= 40);
        for c in x.relative.as_chunks::<33>().0.iter() {
            let last = c
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    surf.sample(Vec3::from(**p))
                        .is_some_and(|(d, _)| d <= 0.0021)
                })
                .map(|(j, _)| j)
                .next_back()
                .expect("support");
            assert!((17..=21).contains(&last));
            assert!(angle(c, last as f32 * 0.01 + 0.03) < 10.);
        }
    }
}
#[test]
#[ignore = "requires a physical GPU, run under ba gpu run"]
fn manufactured_rods_and_contacts() {
    let h = gpu();
    gravity_and_permutation(&h);
    tie(&h);
    beam(&h);
    twist(&h);
    resolution(&h);
    transfer(&h);
    collision(&h);
    friction(&h);
    shoulder(&h);
    many(&h);
    airflow(&h);
    elastic_extension(&h);
}
// The other extrema of the mass-transfer contract: many coincident
// samples, equal-and-opposite flow, an explicitly released arm and no
// hidden energy after cutting to a new take.
fn many(gpu: &Gpu) {
    let mut g = rod(32, Vec3::NEG_Z, 0.32);
    g.population = 50000. / 8192.;
    let pose = Pose::default();
    let rods = vec![g; 8192];
    let s = Settings {
        viscosity: 0.,
        air_density: 0.,
        coupling: 14.,
        gravity: [0.; 3],
        substeps: 2,
        iterations: 5,
        ..Settings::default()
    };
    let mut solver = setup(gpu, &rods, &pose, s);
    let x = solver.advance(&pose).unwrap();
    assert!(x.diagnostics.peak_strain < 0.001 && x.diagnostics.penetration == 0.);
    assert!(x.relative.iter().all(|v| Vec3::from(*v).is_finite()));
    let mut g = rods[0].clone();
    g.velocity = [0.25, 0., 0.];
    let mut reverse = g.clone();
    reverse.velocity = [-0.25, 0., 0.];
    let mut mixed = setup(
        gpu,
        &[g.clone(), reverse.clone()],
        &pose,
        Settings { substeps: 10, ..s },
    );
    let mut bare = setup(
        gpu,
        &[g, reverse],
        &pose,
        Settings {
            substeps: 10,
            coupling: 0.,
            ..s
        },
    );
    let a = mixed.advance(&pose).unwrap();
    let b = bare.advance(&pose).unwrap();
    let sum = (0..33)
        .map(|i| a.relative[i][0] + a.relative[i + 33][0])
        .sum::<f32>();
    assert!(sum.abs() < 0.00033);
    assert!(a.relative[32][0].abs() < b.relative[32][0].abs());
    eprintln!(
        "P12: 8192 coincident guide rows, balanced translation {:.7} m",
        sum / 66.
    );
}
fn airflow(gpu: &Gpu) {
    // Starting from rest, the last element is initially perpendicular to
    // crosswind. Very small step: compare its free impulse to backward Euler.
    let s = Settings {
        gravity: [0.; 3],
        fps: 240.,
        substeps: 1,
        viscosity: 0.,
        ..Settings::default()
    };
    let p = Pose::default();
    let beta =
        0.5 * f64::from(s.air_density * s.cross_drag) * s.fibre.diameter / s.fibre.mass_per_metre();
    for speed in [1., 2., 4., -4.] {
        let g = rod(32, Vec3::NEG_Z, 0.32);
        let mut r = setup(gpu, &[g], &p, s);
        let a = r
            .advance(&Pose {
                wind: [speed, 0., 0.],
                ..p.clone()
            })
            .unwrap();
        let u = speed as f64;
        let expected = (u - ba_hair_gpu::implicit_slip(u, 1. / 240., beta)) / 240.;
        let actual = f64::from(a.relative[32][0]);
        assert!(
            (actual / expected - 1.).abs() < 0.001,
            "{actual} / {expected}"
        );
    }
}
fn elastic_extension(gpu: &Gpu) {
    let p = Pose::default();
    let force = 1.0e-3;
    let s = Settings {
        gravity: [0.; 3],
        tip_force: [0., 0., -force],
        elastic: true,
        viscosity: 0.,
        ..natural()
    };
    let mut sim = setup(gpu, &[rod(32, Vec3::NEG_Z, 0.32)], &p, s);
    let x = hold(&mut sim, &p, 30);
    let strain = (-x.relative[32][2] / 0.32 - 1.) as f64;
    let oracle = f64::from(force) / s.fibre.ea();
    eprintln!("P16: axial {strain:.9}, EA reference {oracle:.9}");
    assert!((strain / oracle - 1.).abs() < 0.02);
}
