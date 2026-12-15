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
}

impl Variant {
    fn legacy() -> Self {
        Self {
            mixed: false,
            foam: None,
        }
    }

    fn from_sequence(seq: &Sequence) -> Self {
        Self {
            mixed: seq.mixed,
            foam: seq.foam,
        }
    }

    fn is_legacy(&self) -> bool {
        !self.mixed && self.foam.is_none()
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
/// Enhanced sequences add spatial mixed optics and two-scale lacy Voronoi
/// distance-to-edge froth. Legacy sequences keep the previous graph verbatim.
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
    }

    if let Some(foam) = variant.foam.as_ref() {
        // Two-scale lacy bubble froth. Bubble radius sets the fine Voronoi
        // cell scale in metre coordinates; clumping blends in a coarser
        // Voronoi web. Cell walls are distance-to-edge thresholds, gated by
        // foam density/edge, aged by dissolve_rate_s, and faded by look.
        let flow_a = attribute("flow_a", 280.)?;
        let flow_b = attribute("flow_b", -540.)?;
        let phase = attribute("flow_mix", -720.)?;
        let radius_m = (foam.bubble_radius_mm * 0.001).max(1e-6);
        let fine_scale = scale / radius_m;
        let clumping = foam.clumping.clamp(0.0, 1.0);
        let coarse_scale = fine_scale / (2.0 + 4.0 * clumping);
        let voronoi = |flow: R, vor_scale: f32, y: f32| -> Result<R, String> {
            let n = node(tree, "ShaderNodeTexVoronoi", -1720., y)?;
            n.set_str("feature", "DISTANCE_TO_EDGE")?;
            n.set_str("distance", "EUCLIDEAN")?;
            input(n, "Scale")?.write("default_value", Arg::Num(vor_scale.into()))?;
            link(tree, flow, 1, input(n, "Vector")?)?;
            Ok(n)
        };
        let wall = |from: R, width: f32, x: f32, y: f32| -> Result<R, String> {
            let n = node(tree, "ShaderNodeMapRange", x, y)?;
            n.set_bool("clamp", true)?;
            link(tree, from, 0, input(n, "Value")?)?;
            input(n, "From Min")?.write("default_value", Arg::Num(0.0))?;
            input(n, "From Max")?.write("default_value", Arg::Num(width.into()))?;
            input(n, "To Min")?.write("default_value", Arg::Num(1.0))?;
            input(n, "To Max")?.write("default_value", Arg::Num(0.0))?;
            Ok(n)
        };
        // Crossfade the two advected webs, never the coordinates:
        // interpolating positions would make the cells swim at the reset.
        let web_at = |flow: R, y: f32| -> Result<R, String> {
            let fine = wall(voronoi(flow, fine_scale, y)?, 0.064, -1480., y)?;
            let coarse = wall(
                voronoi(flow, coarse_scale, y - 370.)?,
                0.085,
                -1480.,
                y - 370.,
            )?;
            let blend = node(tree, "ShaderNodeMixRGB", -1150., y)?;
            constant(blend, 0, clumping)?;
            connect(fine, 0, blend, 1)?;
            connect(coarse, 0, blend, 2)?;
            Ok(blend)
        };
        let web = node(tree, "ShaderNodeMixRGB", -980., 240.)?;
        connect(phase, 2, web, 0)?;
        connect(web_at(flow_a, 520.)?, 0, web, 1)?;
        connect(web_at(flow_b, -440.)?, 0, web, 2)?;
        let density = attribute("foam_density", 900.)?;
        let edge = attribute("foam_edge", 760.)?;
        let age = attribute("foam_age", 620.)?;
        let edge_gain = math("MULTIPLY_ADD", -1480., 840.)?;
        connect(edge, 2, edge_gain, 0)?;
        constant(edge_gain, 1, 0.75)?;
        constant(edge_gain, 2, 0.8)?;
        let age_arg = math("MULTIPLY", -1480., 620.)?;
        connect(age, 2, age_arg, 0)?;
        constant(age_arg, 1, -foam.dissolve_rate_s)?;
        let decay = math("EXPONENT", -1280., 620.)?;
        connect(age_arg, 0, decay, 0)?;
        let coverage = math("MULTIPLY", -1280., 840.)?;
        connect(density, 2, coverage, 0)?;
        connect(edge_gain, 0, coverage, 1)?;
        let aged = math("MULTIPLY", -1080., 760.)?;
        connect(coverage, 0, aged, 0)?;
        connect(decay, 0, aged, 1)?;
        let intensity = math("MULTIPLY", -880., 760.)?;
        connect(aged, 0, intensity, 0)?;
        constant(intensity, 1, 4.0 * look.foam_strength)?;
        let froth_raw = math("MULTIPLY", -880., 400.)?;
        connect(web, 0, froth_raw, 0)?;
        connect(intensity, 0, froth_raw, 1)?;
        let froth = math("MINIMUM", -700., 400.)?;
        connect(froth_raw, 0, froth, 0)?;
        constant(froth, 1, 1.0)?;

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
        constant(rough_delta, 0, 0.82)?;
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
    let revision = if variant.is_legacy() { "v4" } else { "v5" };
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
/// POINT attribute selects liquid spray (0), opaque froth bubbles (1), or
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
    let name = format!("BA V5 drops · {:.16} · {}", look.name, &digest[..16]);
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

    let tint = variant
        .foam
        .as_ref()
        .map(|f| [f.tint[0], f.tint[1], f.tint[2], 1.0])
        .unwrap_or([0.93, 0.96, 0.98, 1.0]);
    let foam_mix = node(tree, "ShaderNodeMixRGB", -900., 760.)?;
    foam_mix.set_str("blend_type", "MIX")?;
    connect(foam_fac, 0, foam_mix, 0)?;
    input(foam_mix, "Color1")?.write("default_value", Arg::Array(&look.base_color))?;
    input(foam_mix, "Color2")?.write("default_value", Arg::Array(&tint))?;
    link(tree, foam_mix, 0, input(bsdf, "Base Color")?)?;

    let one_minus_foam = math("SUBTRACT", -1400., 400.)?;
    constant(one_minus_foam, 0, 1.0)?;
    connect(foam_fac, 0, one_minus_foam, 1)?;
    let trans_foam = math("MULTIPLY", -1180., 400.)?;
    connect(one_minus_foam, 0, trans_foam, 0)?;
    constant(trans_foam, 1, look.transmission_weight)?;
    let one_minus_bubble = math("SUBTRACT", -1400., 220.)?;
    constant(one_minus_bubble, 0, 1.0)?;
    connect(bubble_fac, 0, one_minus_bubble, 1)?;
    let trans_spray = math("MULTIPLY", -980., 400.)?;
    connect(trans_foam, 0, trans_spray, 0)?;
    connect(one_minus_bubble, 0, trans_spray, 1)?;
    let bubble_trans = math("MULTIPLY", -980., 220.)?;
    connect(bubble_fac, 0, bubble_trans, 0)?;
    constant(bubble_trans, 1, 0.95)?;
    let trans = math("ADD", -760., 320.)?;
    connect(trans_spray, 0, trans, 0)?;
    connect(bubble_trans, 0, trans, 1)?;
    link(tree, trans, 0, input(bsdf, "Transmission Weight")?)?;

    let rough_foam = math("MULTIPLY_ADD", -1180., 60.)?;
    connect(foam_fac, 0, rough_foam, 0)?;
    constant(rough_foam, 1, 0.68 - look.roughness)?;
    constant(rough_foam, 2, look.roughness)?;
    let rough_spray = math("MULTIPLY", -980., 60.)?;
    connect(rough_foam, 0, rough_spray, 0)?;
    connect(one_minus_bubble, 0, rough_spray, 1)?;
    let bubble_rough = math("MULTIPLY", -980., -100.)?;
    connect(bubble_fac, 0, bubble_rough, 0)?;
    constant(bubble_rough, 1, 0.04)?;
    let rough = math("ADD", -760., 10.)?;
    connect(rough_spray, 0, rough, 0)?;
    connect(bubble_rough, 0, rough, 1)?;
    link(tree, rough, 0, input(bsdf, "Roughness")?)?;

    let ior = math("MULTIPLY_ADD", -1180., -180.)?;
    connect(bubble_fac, 0, ior, 0)?;
    constant(ior, 1, 1.0 - look.ior)?;
    constant(ior, 2, look.ior)?;
    link(tree, ior, 0, input(bsdf, "IOR")?)?;
    link(tree, foam_fac, 0, input(bsdf, "Sheen Weight")?)?;

    let absorption = volume(
        tree,
        "ShaderNodeVolumeAbsorption",
        look.volume_absorption_color,
        look.volume_absorption_density * scale,
        -320.0,
    )?;
    link(tree, absorption, 0, input(output, "Volume")?)?;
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
    radius.set_str("data_type", "FLOAT")?;
    input(radius, "Name")?.set_str("default_value", "radius")?;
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
