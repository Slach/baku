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
fn surface_detail(
    tree: R,
    bsdf: R,
    look: &BeerLambertLiquidShader,
    scale: f32,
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
    Ok(())
}

/// Name collisions do not grant ownership of a user's shader. Share one
/// managed graph across the take, even for thousands of keyed samples.
fn dielectric(look: &BeerLambertLiquidShader) -> Result<R, String> {
    let materials = R::data()?.ptr("materials")?;
    let scale = R::context()?
        .ptr("scene")?
        .ptr("unit_settings")?
        .num("scale_length")?;
    let digest =
        blake3::hash(&serde_json::to_vec(&(look, scale)).map_err(|e| e.to_string())?).to_hex();
    let name = format!("BA Fluid v4 · {:.22} · {}", look.name, &digest[..16]);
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
        ("Metallic", 0.0),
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
    surface_detail(tree, bsdf, look, scale)?;
    link(tree, bsdf, 0, input(output, "Surface")?)?;
    // Cycles uses sigma_a = (1 - color) * density. The BSDF stays
    // neutral at *both* interfaces; it is optical path length that tints.
    let absorption = volume(
        tree,
        "ShaderNodeVolumeAbsorption",
        look.volume_absorption_color,
        look.volume_absorption_density * scale,
        -320.0,
    )?;
    let medium = if look.volume_scatter_density > 0.0 {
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
    };
    link(tree, medium, 0, input(output, "Volume")?)?;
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
        let default = if seq.auto_material != Some(false)
            && seq
                .layers
                .keys()
                .any(|l| *l != Layer::Vdb && !custom.contains_key(l))
        {
            Some(dielectric(&resolved_look(seq)?)?)
        } else {
            None
        };
        Ok(Self {
            custom,
            default,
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
        let mat = self.custom.get(&layer).copied().or(user).or(self.default);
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
