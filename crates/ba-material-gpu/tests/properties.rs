//! Run with --nocapture to compare decoded-pixel hashes between GPU backends.
use ba_material_gpu::{Maps, PRESETS, generate};
use png::{BitDepth, ColorType};
use std::io::Cursor;

fn pixels(bytes: &[u8], size: u32, color: ColorType, srgb: bool) -> Vec<u8> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    assert_eq!(reader.info().srgb.is_some(), srgb);
    if !srgb {
        assert!(reader.info().source_gamma.is_none());
    }
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut out).unwrap();
    assert_eq!((info.width, info.height), (size, size));
    assert_eq!(info.bit_depth, BitDepth::Eight);
    assert_eq!(info.color_type, color);
    reader.finish().unwrap();
    let pitch = size as usize * color.samples();
    assert_eq!(&out[..pitch], &out[out.len() - pitch..], "row seam");
    for row in out.chunks_exact(pitch) {
        assert_eq!(
            &row[..color.samples()],
            &row[pitch - color.samples()..],
            "column seam"
        );
    }
    out
}

fn decode(m: &Maps, size: u32) -> [Vec<u8>; 5] {
    [
        pixels(&m.albedo, size, ColorType::Rgb, true),
        pixels(&m.normal, size, ColorType::Rgb, false),
        pixels(&m.height, size, ColorType::Grayscale, false),
        pixels(&m.roughness, size, ColorType::Grayscale, false),
        pixels(&m.metallic, size, ColorType::Grayscale, false),
    ]
}

#[test]
fn input_limits() {
    assert!(generate("aluminium", 1024, 0).is_err());
    assert!(generate("brick", 0, 0).is_err());
    assert!(generate("brick", 4097, 0).is_err());
    assert!(generate("brick", u32::MAX, 0).is_err());
}

#[test]
#[ignore = "needs GPU"]
fn complete_seeded_presets() {
    // Exercise partial workgroups, odd row pitches and extreme seeds.
    let size = 257;
    let mut signatures = std::collections::HashSet::new();
    for &name in PRESETS {
        let maps = generate(name, size, u32::MAX).unwrap();
        let data = decode(&maps, size);
        let hash = data.iter().flatten().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        });
        println!("{name}: {hash:016x}");
        assert!(signatures.insert(hash));
        for plane in &data[..4] {
            assert!(plane.iter().min() < plane.iter().max(), "flat {name}");
        }
        let metal = &data[4];
        match name {
            "metal_brushed" => assert!(metal.iter().all(|&v| v == 255)),
            "metal_rusted" | "metal_painted" => assert!(metal.contains(&0) && metal.contains(&255)),
            _ => assert!(metal.iter().all(|&v| v == 0)),
        }
        let different = generate(name, size, 0).unwrap();
        assert!(maps.albedo != different.albedo, "{name}");
        let again = generate(name, size, u32::MAX).unwrap();
        assert!(decode(&again, size) == data, "nondeterministic {name}");
    }
    let one = decode(&generate("wood", 1, 1).unwrap(), 1);
    assert_eq!(one[1], [128, 128, 255]);
}

#[test]
#[ignore = "needs GPU"]
fn normals_follow_periodic_height_including_both_seams() {
    let n = 1024;
    let m = generate("brick", n, 123).unwrap();
    let [_, normals, height, _, _] = decode(&m, n);
    let period = n - 1;
    let h = |x: u32, y: u32| height[((x % period) + n * (y % period)) as usize] as f64;
    for y in 0..n {
        for x in 0..n {
            let nx = h(x + period - 1, y) - h(x + 1, y);
            let ny = h(x, y + 1) - h(x, y + period - 1);
            let nz = 131072.0 / n as f64;
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            let i = (3 * (y * n + x)) as usize;
            for (c, expected) in [nx, ny, nz].into_iter().enumerate() {
                let actual = normals[i + c] as f64 - 127.5;
                assert!(
                    (actual - expected * 127.5 / len).abs() < 0.7,
                    "{x},{y} channel {c}"
                );
            }
        }
    }
}

#[test]
#[ignore = "needs GPU"]
fn water_darkens_and_smooths_the_same_aggregate() {
    let dry = decode(&generate("asphalt", 512, 42).unwrap(), 512);
    let wet = decode(&generate("wet_asphalt", 512, 42).unwrap(), 512);
    let sum = |a: &[u8]| a.iter().map(|&x| x as usize).sum::<usize>();
    assert!(sum(&wet[0]) < sum(&dry[0]));
    assert!(sum(&wet[3]) * 2 < sum(&dry[3]));
    assert!(wet[3].iter().any(|&r| r < 30));
    assert!(wet[3].iter().any(|&r| r > 100));
}

#[test]
#[ignore = "needs GPU"]
fn brick_tone_does_not_step_across_a_mortar_joint() {
    // At 4K the two texels straddling a horizontal mortar centerline
    // differ by fine aggregate, not by the kiln tone of either brick.
    let n = 4096;
    let h = pixels(
        &generate("brick", n, 123).unwrap().height,
        n,
        ColorType::Grayscale,
        false,
    );
    let row = n as usize;
    for i in 0..16 {
        let y = i * 256;
        let prev = if y == 0 { row - 2 } else { y - 1 };
        for x in (0..row).step_by(128) {
            let delta: i32 = (x..x + 128)
                .map(|j| i32::from(h[y * row + j]) - i32::from(h[prev * row + j]))
                .sum();
            assert!(delta.abs() < 128 * 4, "joint ({x},{y}): {delta}/128");
        }
    }
}

#[test]
#[ignore = "needs GPU"]
fn concurrent_recipes_keep_plane_order_and_rotate_before_normals() {
    use ba_material_gpu::{Recipe, generate_group};
    let n = 257;
    let recipe = Recipe {
        preset: "brick",
        size: n,
        seed: 91,
        jointless: true,
        quarter_turns: 0,
    };
    let pair = generate_group(&[
        recipe,
        Recipe {
            quarter_turns: 1,
            ..recipe
        },
    ])
    .unwrap();
    let a = decode(&pair[0].0, n);
    let b = decode(&pair[1].0, n);
    let tiled = decode(&generate("brick", n, 91).unwrap(), n);
    assert_ne!(blake3::hash(&a[2]), blake3::hash(&tiled[2]));
    let w = n as usize;
    for y in 0..w {
        for x in 0..w {
            let i = y * w + x;
            let j = (w - 1 - x) * w + y;
            assert_eq!(&b[0][i * 3..][..3], &a[0][j * 3..][..3]);
            for k in 2..5 {
                assert_eq!(b[k][i], a[k][j]);
            }
            // UV Y points up, PNG rows point down.
            assert_eq!(b[1][i * 3], a[1][j * 3 + 1]);
            assert!((i16::from(b[1][i * 3 + 1]) + i16::from(a[1][j * 3]) - 255).abs() <= 1);
            assert_eq!(b[1][i * 3 + 2], a[1][j * 3 + 2]);
        }
    }
}
