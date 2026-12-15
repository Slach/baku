//! Cycles optics and droplet instancing for both live and cache playback.
//! All datablocks are ordinary Blender data; no frame handlers or shader scripts.

use crate::handlers::asset::rna::{Arg, R};
use ba_fluid_gpu::{
    materials::{BeerLambertLiquidShader, material_preset_by_name},
    sequence::{Layer, Sequence},
};
use blender_sys::rna;
use std::collections::BTreeMap;

const GRAPH: &str = "baku_fluid_graph";
const DROPLETS: &str = "BA Fluid Droplets";

fn node(tree: R, kind: &str, x: f32, y: f32) -> Result<R, String> {
    let node = tree.ptr("nodes")?.make("new", &[Arg::Str(kind)])?;
    node.write("location", Arg::Array(&[x, y]))?;
    Ok(node)
}

fn input(node: R, name: &str) -> Result<R, String> {
    node.ptr("inputs")?.named(name)?.ok_or_else(|| {
        format!(
            "{} missing input '{name}'",
            node.string("bl_idname").unwrap_or_default()
        )
    })
}

fn link(tree: R, out: R, slot: usize, dst: R) -> Result<(), String> {
    tree.ptr("links")?.exec(
        "new",
        &[Arg::Ptr(dst), Arg::Ptr(out.ptr("outputs")?.at(slot)?)],
    )
}

fn link_raw(tree: R, out: R, dst: R) -> Result<(), String> {
    tree.ptr("links")?
        .exec("new", &[Arg::Ptr(dst), Arg::Ptr(out)])
}

fn socket_output(node: R, name: &str) -> Result<R, String> {
    node.ptr("outputs")?.named(name)?.ok_or_else(|| {
        format!(
            "{} missing output '{name}'",
            node.string("bl_idname").unwrap_or_default()
        )
    })
}

#[derive(Clone)]
struct Variant {
    mixed: bool,
    foam: Option<ba_fluid_gpu::FoamConfig>,
    legacy: bool,
}

impl Variant {
    fn legacy() -> Self {
        Self {
            mixed: false,
            foam: None,
            legacy: true,
        }
    }

    fn from_sequence(seq: &Sequence) -> Self {
        Self {
            mixed: seq.mixed,
            foam: seq.foam,
            legacy: seq.legacy_foam(),
        }
    }

    fn is_legacy(&self) -> bool {
        self.legacy
    }
}

fn tagged(id: R, name: &str) -> bool {
    rna::idprop_get(id.0, GRAPH).is_ok_and(|v| v.tag == rna::STRING && v.text() == name)
}

fn volume(tree: R, kind: &str, color: [f32; 3], density: f32, y: f32) -> Result<R, String> {
    let n = node(tree, kind, -550.0, y)?;
    let [r, g, b] = color;
    input(n, "Color")?.write("default_value", Arg::Array(&[r, g, b, 1.0]))?;
    input(n, "Density")?.write("default_value", Arg::Num(density.into()))?;
    Ok(n)
}

/// Cross-fade two short, staggered backtraces instead of stretching the
/// texture by velocity * time forever. The two noise octaves are in metres,
/// independent of the domain and of each frame's changing bounding box.
///
/// Surface optics and three radii of advected spherical films.
fn surface_detail(
    tree: R,
    bsdf: R,
    look: &BeerLambertLiquidShader,
    scale: f32,
    variant: &Variant,
) -> Result<(), String> {
    let attribute = |name: &str, y: f32| -> Result<R, String> {
        let n = node(tree, "ShaderNodeAttribute", -1980., y)?;
        n.set_str("attribute_name", name)?;
        Ok(n)
    };
    let math = |op: &str, x: f32, y: f32| -> Result<R, String> {
        let n = node(tree, "ShaderNodeMath", x, y)?;
        n.set_str("operation", op)?;
        Ok(n)
    };
    let constant = |n: R, i, v: f32| {
        n.ptr("inputs")?
            .at(i)?
            .write("default_value", Arg::Num(v.into()))
    };
    let connect =
        |from: R, slot, to: R, index| link(tree, from, slot, to.ptr("inputs")?.at(index)?);
    let mut ripple_normal = None;
    if look.micro_ripple_strength > 0. {
        let octave = |coord: &str, y: f32| -> Result<R, String> {
            let flow = attribute(coord, y)?;
            let noise = |frequency: f32, y: f32| -> Result<R, String> {
                let n = node(tree, "ShaderNodeTexNoise", -1720., y)?;
                input(n, "Scale")?.write(
                    "default_value",
                    Arg::Num((scale * frequency / look.micro_ripple_scale).into()),
                )?;
                input(n, "Detail")?.write("default_value", Arg::Num(0.))?;
                link(tree, flow, 1, input(n, "Vector")?)?;
                Ok(n)
            };
            let a = noise(1., y)?;
            let b = noise(2.17, y - 480.)?;
            let sum = math("MULTIPLY_ADD", -1490., y)?;
            connect(b, 0, sum, 0)?;
            constant(sum, 1, 0.32)?;
            connect(a, 0, sum, 2)?;
            Ok(sum)
        };
        let a = octave("flow_a", 1800.)?;
        let b = octave("flow_b", 770.)?;
        let cross = node(tree, "ShaderNodeMixRGB", -1210., 1200.)?;
        connect(attribute("flow_mix", -240.)?, 2, cross, 0)?;
        connect(a, 0, cross, 1)?;
        connect(b, 0, cross, 2)?;
        let gain = math("MULTIPLY", -1120., 810.)?;
        connect(attribute("ripple", -430.)?, 2, gain, 0)?;
        constant(gain, 1, look.micro_ripple_strength)?;
        let bump = node(tree, "ShaderNodeBump", -800., 1140.)?;
        link(tree, cross, 0, input(bump, "Height")?)?;
        link(tree, gain, 0, input(bump, "Strength")?)?;
        input(bump, "Distance")?.write(
            "default_value",
            Arg::Num((0.23 * look.micro_ripple_scale / scale).into()),
        )?;
        ripple_normal = Some(bump);
        link(tree, bump, 0, input(bsdf, "Normal")?)?;
        link(tree, bump, 0, input(bsdf, "Coat Normal")?)?;
    }
    if variant.is_legacy() {
        if look.foam_strength > 0. {
            let foam = math("MULTIPLY", -1120., 345.)?;
            connect(attribute("foam", -620.)?, 2, foam, 0)?;
            constant(foam, 1, look.foam_strength)?;
            link(tree, foam, 0, input(bsdf, "Sheen Weight")?)?;
            let rough = math("MULTIPLY_ADD", -800., 345.)?;
            connect(foam, 0, rough, 0)?;
            constant(rough, 1, 0.4)?;
            constant(rough, 2, look.roughness)?;
            link(tree, rough, 0, input(bsdf, "Roughness")?)?;
        }
        return Ok(());
    }

    let mut base_color: Option<R> = None;
    let mut mixed_rough: Option<R> = None;
    let mut mixed_trans: Option<R> = None;
    if variant.mixed {
        // Spatial mixed optics live on POINT attributes. Cycles volumes cannot
        // sample those reliably, so absorption is a surface path Beer term:
        // exp(-sigma_a * ray_length), applied on the backface/exit interface.
        let color_attr = attribute("mix_color", 1340.)?;
        let absorption = attribute("mix_absorption", 1180.)?;
        let separate = node(tree, "ShaderNodeSeparateXYZ", -1760., 1350.)?;
        connect(absorption, 1, separate, 0)?;
        let combine = node(tree, "ShaderNodeCombineXYZ", -1200., 1350.)?;
        let geometry = node(tree, "ShaderNodeNewGeometry", -1980., 1180.)?;
        let light_path = node(tree, "ShaderNodeLightPath", -1980., 1040.)?;
        let ray_length = socket_output(light_path, "Ray Length")?;
        for slot in 0..3 {
            let y = 1400. - slot as f32 * 150.;
            let mul = math("MULTIPLY", -1560., y)?;
            connect(separate, slot, mul, 0)?;
            link_raw(tree, ray_length, mul.ptr("inputs")?.at(1)?)?;
            let neg = math("MULTIPLY", -1400., y)?;
            connect(mul, 0, neg, 0)?;
            constant(neg, 1, -scale)?;
            let exp = math("EXPONENT", -1240., y)?;
            connect(neg, 0, exp, 0)?;
            connect(exp, 0, combine, slot)?;
        }
        let beer = node(tree, "ShaderNodeMixRGB", -1000., 1350.)?;
        beer.set_str("blend_type", "MULTIPLY")?;
        link_raw(
            tree,
            socket_output(geometry, "Backfacing")?,
            input(beer, "Fac")?,
        )?;
        connect(color_attr, 1, beer, 1)?;
        connect(combine, 0, beer, 2)?;
        base_color = Some(beer);
        mixed_rough = Some(attribute("mix_roughness", 760.)?);
        link(
            tree,
            attribute("mix_metallic", 610.)?,
            2,
            input(bsdf, "Metallic")?,
        )?;
        let ior = attribute("mix_ior", 480.)?;
        link(tree, ior, 2, input(bsdf, "IOR")?)?;
        mixed_trans = Some(attribute("mix_transmission", 300.)?);
    }

    if let Some(foam) = variant.foam.as_ref() {
        // Three sections through 3-D spheres, not cell boundaries. A
        // low-frequency warp breaks up the rafts. Limit the backtrace in
        // high shear so round menisci stay round at an overturning crest.
        let map = |source: R, lo: f32, hi: f32, x: f32, y: f32| -> Result<R, String> {
            let n = node(tree, "ShaderNodeMapRange", x, y)?;
            n.set_bool("clamp", true)?;
            n.set_str("interpolation_type", "SMOOTHERSTEP")?;
            connect(source, 0, n, 0)?;
            constant(n, 1, lo)?;
            constant(n, 2, hi)?;
            Ok(n)
        };
        let product = |a: R, b: R, x: f32, y: f32| -> Result<R, String> {
            let n = math("MULTIPLY", x, y)?;
            connect(a, 0, n, 0)?;
            connect(b, 0, n, 1)?;
            Ok(n)
        };
        let affine = |a: R, slot, scale: f32, bias: f32, x: f32, y: f32| -> Result<R, String> {
            let n = math("MULTIPLY_ADD", x, y)?;
            connect(a, slot, n, 0)?;
            constant(n, 1, scale)?;
            constant(n, 2, bias)?;
            Ok(n)
        };
        let geometry = node(tree, "ShaderNodeNewGeometry", -3950., -780.)?;
        let phase = attribute("flow_mix", -1170.)?;
        let radius = (foam.bubble_radius_mm * 0.001 / scale).max(1e-6);
        let raft = |coord: &str, y: f32| -> Result<(R, R, R), String> {
            let advect = node(tree, "ShaderNodeMixRGB", -3550., y)?;
            constant(advect, 0, 0.085)?;
            connect(geometry, 0, advect, 1)?;
            connect(attribute(coord, y)?, 1, advect, 2)?;
            let warp = node(tree, "ShaderNodeTexNoise", -3350., y)?;
            link(tree, advect, 0, input(warp, "Vector")?)?;
            input(warp, "Scale")?.write("default_value", Arg::Num((0.16 / radius).into()))?;
            input(warp, "Detail")?.write("default_value", Arg::Num(2.0))?;
            let shift = node(tree, "ShaderNodeVectorMath", -3100., y)?;
            shift.set_str("operation", "SCALE")?;
            connect(warp, 1, shift, 0)?;
            input(shift, "Scale")?.write("default_value", Arg::Num((radius * 1.35).into()))?;
            let uv = node(tree, "ShaderNodeVectorMath", -2880., y)?;
            uv.set_str("operation", "ADD")?;
            connect(advect, 0, uv, 0)?;
            connect(shift, 0, uv, 1)?;
            let mut rings = None;
            let mut pores = None;
            for (i, ratio) in [1.45, 0.55, 0.16].into_iter().enumerate() {
                let row = y - i as f32 * 310.;
                let cell = node(tree, "ShaderNodeTexVoronoi", -2640., row)?;
                cell.set_str("feature", "F1")?;
                cell.set_str("distance", "EUCLIDEAN")?;
                input(cell, "Scale")?
                    .write("default_value", Arg::Num((0.31 / (ratio * radius)).into()))?;
                link(tree, uv, 0, input(cell, "Vector")?)?;
                // A soft annulus around each local maximum. The hollow
                // interior transmits light until multiple films overlap.
                let d = affine(cell, 0, 1., -0.31, -2420., row)?;
                // Keep a hollow wet lens inside the large rings even in
                // deep foam. Small pores only modulate the creamy core.
                let pit = map(cell, 0.305, 0.075, -2120., row - 160.)?;
                let shade = affine(pit, 0, [0.58, 0.38, 0.24][i], 0., -1880., row - 160.)?;
                pores = Some(if let Some(prev) = pores {
                    let union = math("MAXIMUM", -1640., row - 160.)?;
                    connect(prev, 0, union, 0)?;
                    connect(shade, 0, union, 1)?;
                    union
                } else {
                    shade
                });
                let absolute = math("ABSOLUTE", -2250., row)?;
                connect(d, 0, absolute, 0)?;
                let section = map(absolute, 0.065 + 0.023 * i as f32, 0.002, -2050., row)?;
                let pore = affine(section, 0, [1., 0.81, 0.56][i], 0., -1850., row)?;
                rings = Some(if let Some(old) = rings {
                    let union = math("MAXIMUM", -1680., row)?;
                    connect(old, 0, union, 0)?;
                    connect(pore, 0, union, 1)?;
                    union
                } else {
                    pore
                });
            }
            Ok((rings.unwrap(), warp, pores.unwrap()))
        };
        let (a, na, pa) = raft("flow_a", -1500.)?;
        let (b, nb, pb) = raft("flow_b", -2700.)?;
        let cross = |a: R, b: R, y: f32| -> Result<R, String> {
            let n = node(tree, "ShaderNodeMixRGB", -1390., y)?;
            connect(phase, 2, n, 0)?;
            connect(a, 0, n, 1)?;
            connect(b, 0, n, 2)?;
            Ok(n)
        };
        let rings = cross(a, b, -1600.)?;
        let grain = cross(na, nb, -2070.)?;
        let pores = cross(pa, pb, -2470.)?;
        let edge = affine(attribute("foam_edge", 760.)?, 2, 0.24, 0.86, -1650., 840.)?;
        let age = affine(
            attribute("foam_age", 620.)?,
            2,
            -0.52 * foam.dissolve_rate_s,
            0.,
            -1650.,
            620.,
        )?;
        let drainage = math("EXPONENT", -1410., 620.)?;
        connect(age, 0, drainage, 0)?;
        let density = affine(
            attribute("foam_density", 920.)?,
            2,
            look.foam_strength.sqrt() * 1.12,
            0.,
            -1650.,
            1060.,
        )?;
        let aerated = product(density, edge, -1400., 900.)?;
        let aged = product(aerated, drainage, -1170., 800.)?;
        let breakup = affine(grain, 0, 2.0, 0.025, -1140., 510.)?;
        let thickness = product(aged, breakup, -960., 800.)?;
        let depth = map(thickness, 0.29, 1.18, -760., 980.)?;
        let core = product(
            depth,
            affine(pores, 0, -1., 1., -1120., -2450.)?,
            -660.,
            920.,
        )?;
        let raft_mask = map(thickness, 0.02, 0.48, -760., 620.)?;
        let film = product(raft_mask, rings, -540., 620.)?;
        let opacity = affine(core, 0, -0.49, 0.89, -540., 980.)?;
        let froth = math("MULTIPLY_ADD", -340., 750.)?;
        froth.set_bool("use_clamp", true)?;
        connect(opacity, 0, froth, 0)?;
        connect(film, 0, froth, 1)?;
        connect(affine(core, 0, 0.78, 0., -540., 1230.)?, 0, froth, 2)?;
        let bump = node(tree, "ShaderNodeBump", -320., -1460.)?;
        input(bump, "Distance")?.write("default_value", Arg::Num((0.24 * radius).into()))?;
        input(bump, "Strength")?.write("default_value", Arg::Num(0.59))?;
        if let Some(normal) = ripple_normal {
            link(tree, normal, 0, input(bump, "Normal")?)?;
        }
        link(tree, film, 0, input(bump, "Height")?)?;
        link(tree, bump, 0, input(bsdf, "Normal")?)?;
        link(tree, bump, 0, input(bsdf, "Coat Normal")?)?;
        let scatter = affine(
            core,
            0,
            0.11 - look.subsurface,
            look.subsurface,
            -360.,
            1060.,
        )?;
        link(tree, scatter, 0, input(bsdf, "Subsurface Weight")?)?;
        input(bsdf, "Subsurface Scale")?
            .write("default_value", Arg::Num((radius * 0.21).into()))?;
        let foam_mix = node(tree, "ShaderNodeMixRGB", -520., 520.)?;
        foam_mix.set_str("blend_type", "MIX")?;
        connect(froth, 0, foam_mix, 0)?;
        if let Some(base) = base_color {
            connect(base, 0, foam_mix, 1)?;
        } else {
            input(foam_mix, "Color1")?.write("default_value", Arg::Array(&look.base_color))?;
        }
        let tint = [foam.tint[0], foam.tint[1], foam.tint[2], 1.0];
        input(foam_mix, "Color2")?.write("default_value", Arg::Array(&tint))?;
        link(tree, foam_mix, 0, input(bsdf, "Base Color")?)?;

        let one_minus = math("SUBTRACT", -700., 170.)?;
        constant(one_minus, 0, 1.0)?;
        connect(froth, 0, one_minus, 1)?;
        let trans = math("MULTIPLY", -520., 170.)?;
        connect(one_minus, 0, trans, 0)?;
        if let Some(attr) = mixed_trans {
            connect(attr, 2, trans, 1)?;
        } else {
            constant(trans, 1, look.transmission_weight)?;
        }
        link(tree, trans, 0, input(bsdf, "Transmission Weight")?)?;

        let rough_delta = math("SUBTRACT", -700., 20.)?;
        constant(rough_delta, 0, 0.39)?;
        if let Some(attr) = mixed_rough {
            connect(attr, 2, rough_delta, 1)?;
        } else {
            constant(rough_delta, 1, look.roughness)?;
        }
        let rough = math("MULTIPLY_ADD", -520., 20.)?;
        connect(froth, 0, rough, 0)?;
        connect(rough_delta, 0, rough, 1)?;
        if let Some(attr) = mixed_rough {
            connect(attr, 2, rough, 2)?;
        } else {
            constant(rough, 2, look.roughness)?;
        }
        link(tree, rough, 0, input(bsdf, "Roughness")?)?;
        link(tree, froth, 0, input(bsdf, "Sheen Weight")?)?;
    }
    if variant.foam.is_none() {
        if let Some(base) = base_color {
            link(tree, base, 0, input(bsdf, "Base Color")?)?;
        }
        if let Some(attr) = mixed_rough {
            link(tree, attr, 2, input(bsdf, "Roughness")?)?;
        }
        if let Some(attr) = mixed_trans {
            link(tree, attr, 2, input(bsdf, "Transmission Weight")?)?;
        }
    }
    Ok(())
}

/// Name collisions do not grant ownership of a user's shader. Share one
/// managed graph across the take, even for thousands of keyed samples.
fn dielectric(look: &BeerLambertLiquidShader, variant: &Variant) -> Result<R, String> {
    let materials = R::data()?.ptr("materials")?;
    let scale = R::context()?
        .ptr("scene")?
        .ptr("unit_settings")?
        .num("scale_length")?;
    let digest = if variant.is_legacy() {
        blake3::hash(&serde_json::to_vec(&(look, scale)).map_err(|e| e.to_string())?).to_hex()
    } else {
        let foam = variant
            .foam
            .as_ref()
            .map(|f| (f.tint, f.bubble_radius_mm, f.clumping, f.dissolve_rate_s));
        blake3::hash(
            &serde_json::to_vec(&(look, scale, variant.mixed, foam)).map_err(|e| e.to_string())?,
        )
        .to_hex()
    };
    let revision = if variant.is_legacy() { "v4" } else { "v6" };
    let name = format!(
        "BA Fluid {revision} · {:.22} · {}",
        look.name,
        &digest[..16]
    );
    if let Some(mat) = materials.named(&name)?
        && tagged(mat, &name)
    {
        return Ok(mat);
    }
    let mat = materials.make("new", &[Arg::Str(&name)])?;
    mat.set_bool("use_nodes", true)?;
    let tree = mat.ptr("node_tree")?;
    tree.ptr("nodes")?.exec("clear", &[])?;
    let output = node(tree, "ShaderNodeOutputMaterial", 100.0, 300.0)?;
    let bsdf = node(tree, "ShaderNodeBsdfPrincipled", -250.0, 500.0)?;
    input(bsdf, "Base Color")?.write("default_value", Arg::Array(&look.base_color))?;
    for (key, value) in [
        ("Metallic", look.metallic),
        ("Transmission Weight", look.transmission_weight),
        ("IOR", look.ior),
        ("Roughness", look.roughness),
        ("Specular IOR Level", look.specular),
        ("Subsurface Weight", look.subsurface),
        ("Coat Weight", look.coat_weight),
        ("Coat Roughness", look.coat_roughness),
    ] {
        input(bsdf, key)?.write("default_value", Arg::Num(value.into()))?;
    }
    surface_detail(tree, bsdf, look, scale, variant)?;
    link(tree, bsdf, 0, input(output, "Surface")?)?;
    let medium = if variant.mixed {
        // Mixed absorption is evaluated on the surface from POINT attributes;
        // keep only the spatially constant scatter volume when present.
        if look.volume_scatter_density > 0.0 {
            let scatter = volume(
                tree,
                "ShaderNodeVolumeScatter",
                look.volume_scatter_color,
                look.volume_scatter_density * scale,
                -530.0,
            )?;
            input(scatter, "Anisotropy")?
                .write("default_value", Arg::Num(look.volume_anisotropy.into()))?;
            Some(scatter)
        } else {
            None
        }
    } else {
        // Cycles uses sigma_a = (1 - color) * density. The BSDF stays
        // neutral at *both* interfaces; it is optical path length that tints.
        let absorption = volume(
            tree,
            "ShaderNodeVolumeAbsorption",
            look.volume_absorption_color,
            look.volume_absorption_density * scale,
            -320.0,
        )?;
        Some(if look.volume_scatter_density > 0.0 {
            let scatter = volume(
                tree,
                "ShaderNodeVolumeScatter",
                look.volume_scatter_color,
                look.volume_scatter_density * scale,
                -530.0,
            )?;
            input(scatter, "Anisotropy")?
                .write("default_value", Arg::Num(look.volume_anisotropy.into()))?;
            let sum = node(tree, "ShaderNodeAddShader", -245.0, -350.0)?;
            link(tree, absorption, 0, sum.ptr("inputs")?.at(0)?)?;
            link(tree, scatter, 0, sum.ptr("inputs")?.at(1)?)?;
            sum
        } else {
            absorption
        })
    };
    if let Some(medium) = medium {
        link(tree, medium, 0, input(output, "Volume")?)?;
    }
    mat.custom(GRAPH, Arg::Str(&name))?;
    Ok(mat)
}

/// 3D droplet shader shared by spray/embedded whitewater instances. The kind
/// POINT attribute selects airborne liquid (0), floating films (1), or
/// clear air bubbles (2) without adding surface froth to other layers.
fn droplet_material(look: &BeerLambertLiquidShader, variant: &Variant) -> Result<R, String> {
    let materials = R::data()?.ptr("materials")?;
    let scale = R::context()?
        .ptr("scene")?
        .ptr("unit_settings")?
        .num("scale_length")?;
    let foam_key = variant
        .foam
        .as_ref()
        .map(|f| (f.tint, f.bubble_radius_mm, f.clumping, f.dissolve_rate_s));
    let digest = blake3::hash(
        &serde_json::to_vec(&(look, scale, variant.mixed, foam_key)).map_err(|e| e.to_string())?,
    )
    .to_hex();
    let name = format!("BA V6 drops · {:.16} · {}", look.name, &digest[..16]);
    if let Some(mat) = materials.named(&name)?
        && tagged(mat, &name)
    {
        return Ok(mat);
    }
    let mat = materials.make("new", &[Arg::Str(&name)])?;
    mat.set_bool("use_nodes", true)?;
    let tree = mat.ptr("node_tree")?;
    tree.ptr("nodes")?.exec("clear", &[])?;
    let output = node(tree, "ShaderNodeOutputMaterial", 100.0, 300.0)?;
    let bsdf = node(tree, "ShaderNodeBsdfPrincipled", -250.0, 500.0)?;
    input(bsdf, "Base Color")?.write("default_value", Arg::Array(&look.base_color))?;
    for (key, value) in [
        ("Metallic", look.metallic),
        ("Transmission Weight", look.transmission_weight),
        ("IOR", look.ior),
        ("Roughness", look.roughness),
        ("Specular IOR Level", look.specular),
        ("Subsurface Weight", look.subsurface),
        ("Coat Weight", look.coat_weight),
        ("Coat Roughness", look.coat_roughness),
    ] {
        input(bsdf, key)?.write("default_value", Arg::Num(value.into()))?;
    }
    let attribute = |name: &str, y: f32| -> Result<R, String> {
        let n = node(tree, "ShaderNodeAttribute", -1980., y)?;
        n.set_str("attribute_name", name)?;
        Ok(n)
    };
    let math = |op: &str, x: f32, y: f32| -> Result<R, String> {
        let n = node(tree, "ShaderNodeMath", x, y)?;
        n.set_str("operation", op)?;
        Ok(n)
    };
    let constant = |n: R, i, v: f32| {
        n.ptr("inputs")?
            .at(i)?
            .write("default_value", Arg::Num(v.into()))
    };
    let connect =
        |from: R, slot, to: R, index| link(tree, from, slot, to.ptr("inputs")?.at(index)?);
    let kind = attribute("kind", 520.)?;
    kind.set_str("attribute_type", "INSTANCER")?;
    let foam_fac = math("COMPARE", -1720., 560.)?;
    connect(kind, 2, foam_fac, 0)?;
    constant(foam_fac, 1, 1.0)?;
    constant(foam_fac, 2, 0.5)?;
    let bubble_fac = math("COMPARE", -1720., 360.)?;
    connect(kind, 2, bubble_fac, 0)?;
    constant(bubble_fac, 1, 2.0)?;
    constant(bubble_fac, 2, 0.5)?;

    // A droplet is a thin refracting lens. Do not give it the opaque
    // color or subsurface thickness of an entire column of the carrier.
    let tint = variant.foam.map_or([1.; 3], |f| f.tint);
    let dye = look.base_color.map(|c| 0.84 + 0.16 * c);
    let surface = node(tree, "ShaderNodeMixRGB", -860., 750.)?;
    connect(foam_fac, 0, surface, 0)?;
    input(surface, "Color1")?.write("default_value", Arg::Array(&dye))?;
    input(surface, "Color2")?.write(
        "default_value",
        Arg::Array(&[tint[0], tint[1], tint[2], 1.]),
    )?;
    let clear = node(tree, "ShaderNodeMixRGB", -580., 750.)?;
    connect(bubble_fac, 0, clear, 0)?;
    connect(surface, 0, clear, 1)?;
    input(clear, "Color2")?.write("default_value", Arg::Array(&[1.; 4]))?;
    link(tree, clear, 0, input(bsdf, "Base Color")?)?;
    for (key, lo, hi, y) in [
        ("Transmission Weight", 0.985, 0.64, 440.),
        ("Roughness", 0.036, 0.145, 180.),
    ] {
        let v = math("MULTIPLY_ADD", -820., y)?;
        connect(foam_fac, 0, v, 0)?;
        constant(v, 1, hi - lo)?;
        constant(v, 2, lo)?;
        link(tree, v, 0, input(bsdf, key)?)?;
    }
    input(bsdf, "Subsurface Weight")?.write("default_value", Arg::Num(0.0))?;
    input(bsdf, "Coat Weight")?.write("default_value", Arg::Num(0.32))?;
    input(bsdf, "Coat Roughness")?.write("default_value", Arg::Num(0.026))?;
    let ior = math("MULTIPLY_ADD", -820., -60.)?;
    connect(bubble_fac, 0, ior, 0)?;
    constant(ior, 1, 1. / look.ior - look.ior)?;
    constant(ior, 2, look.ior)?;
    link(tree, ior, 0, input(bsdf, "IOR")?)?;
    link(tree, bsdf, 0, input(output, "Surface")?)?;
    mat.custom(GRAPH, Arg::Str(&name))?;
    Ok(mat)
}

pub(super) fn resolved_look(seq: &Sequence) -> Result<BeerLambertLiquidShader, String> {
    if let Some(optics) = &seq.optics {
        return Ok(optics.clone());
    }
    let preset = seq.look.as_deref().unwrap_or("water");
    material_preset_by_name(preset)
        .ok_or_else(|| format!("unknown liquid look '{preset}'"))?
        .as_liquid()
        .cloned()
        .ok_or_else(|| "a gas shader cannot shade a liquid".to_string())
}

pub(super) struct Materials {
    custom: BTreeMap<Layer, R>,
    default: Option<R>,
    liquid: Option<R>,
    droplets: Option<R>,
    instances: Option<(Option<String>, R)>,
}

impl Materials {
    pub(super) fn resolve(seq: &Sequence, names: &BTreeMap<Layer, String>) -> Result<Self, String> {
        let materials = R::data()?.ptr("materials")?;
        let mut custom = BTreeMap::new();
        for (&layer, name) in names {
            let mat = materials
                .named(name)?
                .ok_or_else(|| format!("material '{name}' not found"))?;
            custom.insert(layer, mat);
        }
        let variant = Variant::from_sequence(seq);
        let auto = |layer: Layer| seq.auto_material != Some(false) && !custom.contains_key(&layer);
        let has_liquid = seq.layers.contains_key(&Layer::Liquid) && auto(Layer::Liquid);
        let has_spray =
            (seq.layers.contains_key(&Layer::Spray) || seq.embedded_spray()) && auto(Layer::Spray);
        let has_other = seq.layers.keys().any(|layer| {
            !matches!(*layer, Layer::Vdb | Layer::Liquid | Layer::Spray) && auto(*layer)
        });
        let mut default = None;
        let mut liquid = None;
        let mut droplets = None;
        if has_liquid || has_spray || has_other {
            let look = resolved_look(seq)?;
            if variant.is_legacy() {
                default = Some(dielectric(&look, &variant)?);
            } else {
                if has_liquid {
                    liquid = Some(dielectric(&look, &variant)?);
                }
                if has_other {
                    // Mixed optics and froth are liquid-surface features only;
                    // wetting, thin film and shallow water keep the old graph.
                    default = Some(dielectric(&look, &Variant::legacy())?);
                }
                if has_spray {
                    droplets = Some(droplet_material(&look, &variant)?);
                }
            }
        }
        Ok(Self {
            custom,
            default,
            liquid,
            droplets,
            instances: None,
        })
    }

    pub(super) fn bind(&mut self, object: R, layer: Layer, prior: Option<R>) -> Result<(), String> {
        let previous = prior
            .map(|ob| ob.opt("active_material"))
            .transpose()?
            .flatten();
        let user =
            previous.filter(|m| !rna::idprop_get(m.0, GRAPH).is_ok_and(|v| v.tag == rna::STRING));
        let mat = self.custom.get(&layer).copied().or(user).or(match layer {
            Layer::Liquid => self.liquid.or(self.default),
            Layer::Spray => self.droplets.or(self.default),
            _ => self.default,
        });
        if let Some(mat) = mat {
            object.set_ptr("active_material", Some(mat))?;
        }
        let modifiers = object.ptr("modifiers")?;
        let existing = modifiers.named(DROPLETS)?;
        if layer != Layer::Spray {
            if let Some(m) = existing
                && m.string("type")? == "NODES"
                && let Some(tree) = m.opt("node_group")?
                && tagged(tree, DROPLETS)
            {
                modifiers.exec("remove", &[Arg::Ptr(m)])?;
            }
            return Ok(());
        }
        let key = mat.map(|m| m.string("name")).transpose()?;
        let tree = match &self.instances {
            Some((name, group)) if name == &key => *group,
            _ => {
                let group = droplet_instances(mat)?;
                self.instances = Some((key, group));
                group
            }
        };
        let modifier = match existing {
            Some(m)
                if m.string("type")? == "NODES"
                    && m.opt("node_group")?
                        .is_some_and(|tree| tagged(tree, DROPLETS)) =>
            {
                m
            }
            Some(_) => return Err(format!("'{DROPLETS}' modifier is in use")),
            None => modifiers.make("new", &[Arg::Str(DROPLETS), Arg::Str("NODES")])?,
        };
        modifier.set_ptr("node_group", Some(tree))
    }
}

/// Loose mesh vertices are compact to store and preserve arbitrary named
/// attributes. Instances are closed, smooth, refractive spheres to Cycles.
fn droplet_instances(mat: Option<R>) -> Result<R, String> {
    let groups = R::data()?.ptr("node_groups")?;
    let name = format!(
        "{DROPLETS} · {}",
        mat.map(|m| m.string("name"))
            .transpose()?
            .unwrap_or_default()
    );
    if let Some(tree) = groups.named(&name)?
        && tagged(tree, DROPLETS)
    {
        return Ok(tree);
    }
    let tree = groups.make("new", &[Arg::Str(&name), Arg::Str("GeometryNodeTree")])?;
    for dir in ["INPUT", "OUTPUT"] {
        tree.ptr("interface")?.make(
            "new_socket",
            &[
                Arg::Str("Geometry"),
                Arg::Skip,
                Arg::Str(dir),
                Arg::Str("NodeSocketGeometry"),
            ],
        )?;
    }
    let source = node(tree, "NodeGroupInput", -250.0, 300.0)?;
    let out = node(tree, "NodeGroupOutput", 350.0, 200.0)?;
    let points = node(tree, "GeometryNodeInstanceOnPoints", 50.0, 200.0)?;
    let radius = node(tree, "GeometryNodeInputNamedAttribute", -250.0, -300.0)?;
    radius.set_str("data_type", "FLOAT_VECTOR")?;
    input(radius, "Name")?.set_str("default_value", "drop_axes")?;
    let velocity = node(tree, "GeometryNodeInputNamedAttribute", -720., -410.)?;
    velocity.set_str("data_type", "FLOAT_VECTOR")?;
    input(velocity, "Name")?.set_str("default_value", "velocity")?;
    let align = node(tree, "FunctionNodeAlignRotationToVector", -460., -410.)?;
    align.set_str("axis", "Z")?;
    link(tree, velocity, 0, input(align, "Vector")?)?;
    link(tree, align, 0, input(points, "Rotation")?)?;
    let ball = node(tree, "GeometryNodeMeshIcoSphere", -750.0, 0.0)?;
    input(ball, "Radius")?.write("default_value", Arg::Num(1.0))?;
    input(ball, "Subdivisions")?.set_int("default_value", 2)?;
    let smooth = node(tree, "GeometryNodeSetShadeSmooth", -520.0, 0.0)?;
    link(tree, ball, 0, smooth.ptr("inputs")?.at(0)?)?;
    let geometry = if let Some(material) = mat {
        let set = node(tree, "GeometryNodeSetMaterial", -275.0, 0.0)?;
        input(set, "Material")?.set_ptr("default_value", Some(material))?;
        link(tree, smooth, 0, input(set, "Geometry")?)?;
        set
    } else {
        smooth
    };
    link(tree, source, 0, input(points, "Points")?)?;
    link(tree, geometry, 0, input(points, "Instance")?)?;
    link(tree, radius, 0, input(points, "Scale")?)?;
    link(tree, points, 0, out.ptr("inputs")?.at(0)?)?;
    tree.custom(GRAPH, Arg::Str(DROPLETS))?;
    Ok(tree)
}
