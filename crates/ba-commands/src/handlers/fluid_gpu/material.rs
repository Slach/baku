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
// Review calibration: wet surface / resolved glints / diffuse core.
// Keep the same projected-area scale when varying raster pitch.
const SURFACE_SHARE: f32 = 0.10;
const FILM_SHARE: f32 = 0.25;
const CORE_SHARE: f32 = 1. - SURFACE_SHARE - FILM_SHARE;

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
    phase_sss: bool,
    foam: Option<ba_fluid_gpu::FoamConfig>,
    legacy: bool,
}

impl Variant {
    fn legacy() -> Self {
        Self {
            mixed: false,
            phase_sss: false,
            foam: None,
            legacy: true,
        }
    }

    fn from_sequence(seq: &Sequence) -> Self {
        Self {
            mixed: seq.mixed,
            phase_sss: seq.phase_sss,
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
/// Surface optics and the integrated, unresolved fraction of the film.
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
        if variant.phase_sss {
            // Subsurface belongs to the transported material. The carrier
            // can remain completely clear outside the mixing front.
            link(
                tree,
                attribute("mix_subsurface", 160.)?,
                2,
                input(bsdf, "Subsurface Weight")?,
            )?;
            input(bsdf, "Subsurface Scale")?.write(
                "default_value",
                Arg::Num(0.001 / f64::from(scale.max(1e-6))),
            )?;
            input(bsdf, "Subsurface Radius")?
                .write("default_value", Arg::Array(&[1.0, 0.76, 0.49]))?;
        }
    }

    if let Some(foam) = variant.foam.as_ref() {
        // Resolve only the low-frequency, optically thick part here. The
        // menisci are geometry in the spray layer, not texture features.
        let coverage = math("MULTIPLY", -1530., 920.)?;
        connect(attribute("foam_density", 920.)?, 2, coverage, 0)?;
        constant(coverage, 1, look.foam_strength.sqrt())?;
        let decay = math("MULTIPLY", -1530., 660.)?;
        connect(attribute("foam_age", 660.)?, 2, decay, 0)?;
        constant(decay, 1, -0.65 * foam.dissolve_rate_s)?;
        let drainage = math("EXPONENT", -1340., 660.)?;
        connect(decay, 0, drainage, 0)?;
        let depth = math("MULTIPLY", -1120., 920.)?;
        connect(coverage, 0, depth, 0)?;
        connect(drainage, 0, depth, 1)?;
        // Invert the coverage transfer and spend only the unresolved
        // surface share here: 1 - exp(-share * tau), tau=-ln(1-C).
        // Hold film and volume paths to separate shares of the same budget.
        let uncovered = math("SUBTRACT", -1050., 1100.)?;
        constant(uncovered, 0, 1.)?;
        connect(depth, 0, uncovered, 1)?;
        let floor = math("MAXIMUM", -830., 1100.)?;
        connect(uncovered, 0, floor, 0)?;
        constant(floor, 1, 1e-5)?;
        let transmitted = math("POWER", -610., 1100.)?;
        connect(floor, 0, transmitted, 0)?;
        constant(transmitted, 1, SURFACE_SHARE)?;
        let froth = math("SUBTRACT", -405., 1100.)?;
        constant(froth, 0, 1.)?;
        connect(transmitted, 0, froth, 1)?;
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
    let revision = if variant.is_legacy() {
        "v4"
    } else if variant.foam.is_some() {
        "optical-depth-6"
    } else if variant.phase_sss {
        "v8"
    } else {
        "v6"
    };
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
    let name = format!("BA V7 drops · {:.16} · {}", look.name, &digest[..16]);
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
        ("Transmission Weight", 0.995, 0.76, 440.),
        ("Roughness", 0.032, 0.085, 180.),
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

/// Cycles points have a front hit but no exit interface. Model a soap
/// film with clear throughput at normal incidence and a wet reflective
/// rim at grazing incidence. Only closed instances refract a ray twice.
fn film_material(foam: ba_fluid_gpu::FoamConfig) -> Result<R, String> {
    let materials = R::data()?.ptr("materials")?;
    let digest = blake3::hash(&serde_json::to_vec(&foam.tint).map_err(|e| e.to_string())?).to_hex();
    let name = format!("BA AB6 film · {}", &digest[..16]);
    if let Some(mat) = materials.named(&name)?
        && tagged(mat, &name)
    {
        return Ok(mat);
    }
    let mat = materials.make("new", &[Arg::Str(&name)])?;
    mat.set_bool("use_nodes", true)?;
    let tree = mat.ptr("node_tree")?;
    tree.ptr("nodes")?.exec("clear", &[])?;
    let output = node(tree, "ShaderNodeOutputMaterial", 220., 0.)?;
    let clear = node(tree, "ShaderNodeBsdfTransparent", -380., 240.)?;
    let film = node(tree, "ShaderNodeBsdfPrincipled", -380., -40.)?;
    let [r, g, b] = foam.tint;
    input(film, "Base Color")?.write("default_value", Arg::Array(&[r, g, b, 1.]))?;
    for (key, value) in [
        ("Roughness", 0.049),
        ("Specular IOR Level", 1.),
        ("IOR", 1.333),
        ("Coat Weight", 0.54),
        ("Coat Roughness", 0.027),
        ("Thin Film IOR", 1.38),
    ] {
        input(film, key)?.write("default_value", Arg::Num(value))?;
    }
    let radius = node(tree, "ShaderNodePointInfo", -950., -180.)?;
    let thickness = node(tree, "ShaderNodeMath", -700., -180.)?;
    thickness.set_str("operation", "MULTIPLY")?;
    link_raw(
        tree,
        socket_output(radius, "Radius")?,
        thickness.ptr("inputs")?.at(0)?,
    )?;
    thickness
        .ptr("inputs")?
        .at(1)?
        .write("default_value", Arg::Num(285_000.))?;
    link(tree, thickness, 0, input(film, "Thin Film Thickness")?)?;
    let fresnel = node(tree, "ShaderNodeFresnel", -960., 340.)?;
    input(fresnel, "IOR")?.write("default_value", Arg::Num(1.333))?;
    let weight = node(tree, "ShaderNodeMath", -710., 340.)?;
    weight.set_str("operation", "MULTIPLY_ADD")?;
    weight.set_bool("use_clamp", true)?;
    link(tree, fresnel, 0, weight.ptr("inputs")?.at(0)?)?;
    weight
        .ptr("inputs")?
        .at(1)?
        .write("default_value", Arg::Num(f64::from(2. * FILM_SHARE)))?;
    weight
        .ptr("inputs")?
        .at(2)?
        .write("default_value", Arg::Num(f64::from(0.12 * FILM_SHARE)))?;
    let mix = node(tree, "ShaderNodeMixShader", 0., 160.)?;
    for (i, src) in [weight, clear, film].into_iter().enumerate() {
        link(tree, src, 0, mix.ptr("inputs")?.at(i)?)?;
    }
    link(tree, mix, 0, input(output, "Surface")?)?;
    mat.custom(GRAPH, Arg::Str(&name))?;
    Ok(mat)
}

#[derive(Clone, Copy)]
struct Raft {
    film: R,
    fog: R,
    pitch: f32,
    filtered: bool,
}
/// A second, independent material for the VDB component. A point sphere
/// itself has no volume interior in Cycles. Scale extinction with voxel
/// pitch so changing the physical scene scale does not change opacity.
fn froth_volume(foam: ba_fluid_gpu::FoamConfig, pitch: f32) -> Result<R, String> {
    let materials = R::data()?.ptr("materials")?;
    let digest = blake3::hash(
        &serde_json::to_vec(&(foam.tint, pitch, foam.bubble_radius_mm))
            .map_err(|e| e.to_string())?,
    )
    .to_hex();
    let name = format!("BA AB6 mist · {}", &digest[..16]);
    if let Some(mat) = materials.named(&name)?
        && tagged(mat, &name)
    {
        return Ok(mat);
    }
    let mat = materials.make("new", &[Arg::Str(&name)])?;
    mat.set_bool("use_nodes", true)?;
    let tree = mat.ptr("node_tree")?;
    tree.ptr("nodes")?.exec("clear", &[])?;
    let output = node(tree, "ShaderNodeOutputMaterial", 100., 0.)?;
    let scatter = volume(tree, "ShaderNodeVolumeScatter", foam.tint, 1., 0.)?;
    let info = node(tree, "ShaderNodeVolumeInfo", -1000., 0.)?;
    let gain = node(tree, "ShaderNodeMath", -780., 0.)?;
    gain.set_str("operation", "MULTIPLY")?;
    link_raw(
        tree,
        socket_output(info, "Density")?,
        gain.ptr("inputs")?.at(0)?,
    )?;
    // Projected area per volume of monodisperse spheres: 3φ/(4r).
    // Radius is the configured upper bound, not the VDB sample spacing.
    let r = (0.001 * foam.bubble_radius_mm).max(1e-5);
    let extinction = CORE_SHARE * 3. * 0.32 / (4. * r);
    gain.ptr("inputs")?
        .at(1)?
        .write("default_value", Arg::Num(extinction.into()))?;
    link(tree, gain, 0, input(scatter, "Density")?)?;
    input(scatter, "Anisotropy")?.write("default_value", Arg::Num(0.36))?;
    link(tree, scatter, 0, input(output, "Volume")?)?;
    mat.custom(GRAPH, Arg::Str(&name))?;
    Ok(mat)
}

pub(super) struct Materials {
    core: Option<Raft>,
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
        let mut core = None;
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
                    if let Some(foam) = variant.foam {
                        let dx = (seq.domain_max[0] - seq.domain_min[0]) / seq.resolution[0] as f32;
                        if !dx.is_finite() || dx <= 0.0 {
                            return Err("invalid foam grid pitch".into());
                        }
                        let filtered = seq.filtered_drops();
                        let pitch = if seq.fine_foam() {
                            foam.voxel_pitch(dx)
                        } else if filtered {
                            2. * foam.voxel_pitch(dx)
                        } else {
                            (0.28 * dx).max(0.00075 * foam.bubble_radius_mm)
                        };
                        core = Some(Raft {
                            film: film_material(foam)?,
                            fog: froth_volume(foam, pitch)?,
                            pitch,
                            filtered,
                        });
                    }
                }
            }
        }
        Ok(Self {
            custom,
            default,
            liquid,
            droplets,
            core,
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
                let core = if user.is_none() { self.core } else { None };
                let group = droplet_instances(mat, core)?;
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
fn droplet_instances(mat: Option<R>, core: Option<Raft>) -> Result<R, String> {
    let groups = R::data()?.ptr("node_groups")?;
    let key = (
        mat.map(|m| m.string("name")).transpose()?,
        core.map(|raft| raft.filtered),
        core.map(|raft| raft.fog.string("name")).transpose()?,
    );
    let digest = blake3::hash(&serde_json::to_vec(&key).map_err(|e| e.to_string())?).to_hex();
    let name = format!("{DROPLETS} · {}", &digest[..16]);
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
    link(tree, geometry, 0, input(points, "Instance")?)?;
    link(tree, radius, 0, input(points, "Scale")?)?;
    if let Some(Raft {
        film: film_mat,
        fog,
        pitch,
        filtered,
    }) = core
    {
        // Convert the binary cache's loose vertex columns to a real POINTCLOUD
        // at evaluation time. Named POINT attributes (including velocity)
        // follow the points. Keep closed instances for
        // ballistic spray and refractive underwater air cavities.
        let kind = node(tree, "GeometryNodeInputNamedAttribute", -1050., 720.)?;
        kind.set_str("data_type", "FLOAT")?;
        input(kind, "Name")?.set_str("default_value", "kind")?;
        let split = node(tree, "GeometryNodeSeparateGeometry", -800., 720.)?;
        split.set_str("domain", "POINT")?;
        link(tree, source, 0, input(split, "Geometry")?)?;
        let floating = node(tree, "ShaderNodeMath", -1020., 960.)?;
        floating.set_str("operation", "COMPARE")?;
        link(tree, kind, 0, floating.ptr("inputs")?.at(0)?)?;
        floating
            .ptr("inputs")?
            .at(1)?
            .write("default_value", Arg::Num(1.))?;
        floating
            .ptr("inputs")?
            .at(2)?
            .write("default_value", Arg::Num(0.5))?;
        link(tree, floating, 0, input(split, "Selection")?)?;
        link(tree, split, 1, input(points, "Points")?)?;
        let size = node(tree, "GeometryNodeInputNamedAttribute", -800., 460.)?;
        size.set_str("data_type", "FLOAT")?;
        input(size, "Name")?.set_str(
            "default_value",
            if filtered { "film_radius" } else { "radius" },
        )?;
        let cloud = node(tree, "GeometryNodeMeshToPoints", -520., 720.)?;
        cloud.set_str("mode", "VERTICES")?;
        link(tree, split, 0, input(cloud, "Mesh")?)?;
        link(tree, size, 0, input(cloud, "Radius")?)?;
        let film = node(tree, "GeometryNodeSetMaterial", -260., 720.)?;
        input(film, "Material")?.set_ptr("default_value", Some(film_mat))?;
        link(tree, cloud, 0, input(film, "Geometry")?)?;

        // Sparse OpenVDB density, generated only from floating films. The density grid remains local to the evaluated geometry set.
        let fog_grid = node(tree, "GeometryNodePointsToVolume", -260., 1150.)?;
        input(fog_grid, "Resolution Mode")?.set_str("default_value", "Size")?;
        input(fog_grid, "Voxel Size")?.write("default_value", Arg::Num(pitch.into()))?;
        input(fog_grid, "Density")?.write("default_value", Arg::Num(1.0))?;
        let support = if filtered {
            let r = node(tree, "GeometryNodeInputNamedAttribute", -520., 1080.)?;
            r.set_str("data_type", "FLOAT")?;
            input(r, "Name")?.set_str("default_value", "fog_radius")?;
            r
        } else {
            let support = node(tree, "ShaderNodeMath", -520., 1080.)?;
            support.set_str("operation", "MULTIPLY")?;
            link(tree, size, 0, support.ptr("inputs")?.at(0)?)?;
            support
                .ptr("inputs")?
                .at(1)?
                .write("default_value", Arg::Num(1.85))?;
            support
        };
        // Bound voxel work even when importing external point radii.
        let limit = node(tree, "ShaderNodeMath", -460., 1300.)?;
        limit.set_str("operation", "MINIMUM")?;
        link(tree, support, 0, limit.ptr("inputs")?.at(0)?)?;
        limit.ptr("inputs")?.at(1)?.write(
            "default_value",
            Arg::Num(((if filtered { 4. } else { 3. }) * pitch).into()),
        )?;
        link(tree, limit, 0, input(fog_grid, "Radius")?)?;
        // Keep the decaying density of a re-submerged raft, independent
        // of the discrete material split. A clipped (zero radius) film
        // must not contribute even a single minimum-size VDB voxel.
        let carriers = if filtered {
            let active = node(tree, "ShaderNodeMath", -1020., 1250.)?;
            active.set_str("operation", "GREATER_THAN")?;
            link(tree, support, 0, active.ptr("inputs")?.at(0)?)?;
            active
                .ptr("inputs")?
                .at(1)?
                .write("default_value", Arg::Num(0.))?;
            let carriers = node(tree, "GeometryNodeMeshToPoints", -780., 1250.)?;
            carriers.set_str("mode", "VERTICES")?;
            link(tree, source, 0, input(carriers, "Mesh")?)?;
            link(tree, active, 0, input(carriers, "Selection")?)?;
            link(tree, limit, 0, input(carriers, "Radius")?)?;
            carriers
        } else {
            cloud
        };
        link(tree, carriers, 0, input(fog_grid, "Points")?)?;
        let veil = node(tree, "GeometryNodeSetMaterial", 0., 1150.)?;
        input(veil, "Material")?.set_ptr("default_value", Some(fog))?;
        link(tree, fog_grid, 0, input(veil, "Geometry")?)?;
        let join = node(tree, "GeometryNodeJoinGeometry", 240., 620.)?;
        for component in [veil, film, points] {
            link(tree, component, 0, input(join, "Geometry")?)?;
        }
        link(tree, join, 0, out.ptr("inputs")?.at(0)?)?;
    } else {
        link(tree, source, 0, input(points, "Points")?)?;
        link(tree, points, 0, out.ptr("inputs")?.at(0)?)?;
    }
    tree.custom(GRAPH, Arg::Str(DROPLETS))?;
    Ok(tree)
}
