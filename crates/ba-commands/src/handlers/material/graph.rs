//! Shader construction. New nodes coexist with the old graph until every
//! socket and link has succeeded. Controls have stable names for render variants.
use super::{Arg, BTreeMap, Color, Mask, Projection, R, Rna, Spec};

#[derive(Clone, Copy)]
enum Signal {
    Link(R),
    Scalar(f32),
    Rgb(Color),
}
use Signal::{Link, Rgb, Scalar};

struct Graph {
    verify: bool,
    connections: usize,
    nodes: R,
    links: R,
    added: Vec<(R, String)>,
    // Horizontal data flow, with a stack of nodes in each column.
    rows: BTreeMap<usize, f32>,
}

fn socket(node: R, side: &str, name: &str) -> Rna<R> {
    node.ptr(side)?.named(name)?.ok_or_else(|| {
        format!(
            "{} missing {side} socket '{name}'",
            node.string("bl_idname").unwrap_or_default()
        )
    })
}

fn output(node: R, name: &str) -> Rna<Signal> {
    Ok(Link(socket(node, "outputs", name)?))
}

impl Graph {
    fn node(&mut self, kind: &str, label: &str, col: usize) -> Rna<R> {
        // Blender would otherwise suffix the new Math/Mix nodes differently
        // on every rebuild, since the previous graph is still present.
        let name = if label.is_empty() {
            format!(
                "BA {} {:02}",
                kind.trim_start_matches("ShaderNode"),
                self.added.len()
            )
        } else {
            label.to_owned()
        };
        if self.verify {
            let node = self.nodes.named(&name)?.ok_or("missing node")?;
            if node.string("bl_idname")? != kind || node.boolean("mute")? {
                return Err("modified node".into());
            }
            self.added.push((node, name));
            return Ok(node);
        }
        let node = self.nodes.make("new", &[Arg::Str(kind)])?;
        self.added.push((node, name));
        let y = self.rows.entry(col).or_default();
        node.write("location", Arg::Array(&[col as f32 * 300. - 2200., *y]))?;
        *y -= match kind {
            "ShaderNodeValue" => 140.,
            "ShaderNodeTexImage" | "ShaderNodeTexNoise" => 400.,
            _ => 290.,
        };
        if label.starts_with("BA ") {
            node.set_str("label", label)?;
        }
        Ok(node)
    }

    // Replay the same recipe read-only on repeated builds. Node IDs are
    // serialized by Blender, so recreating an equivalent graph changes its
    // digest, invalidates cached tiles and can discard editor layout.
    fn property(&self, dst: R, key: &str, value: Arg<'_>) -> Rna<()> {
        if !self.verify {
            return dst.write(key, value);
        }
        let matches = match value {
            Arg::Str(text) => dst.string(key)? == text,
            Arg::Bool(b) => dst.boolean(key)? == b,
            Arg::Num(n) => dst.num(key)? == n as f32,
            Arg::Array(a) => dst.array(key)? == a,
            Arg::Ptr(p) => dst.ptr(key)?.0 == p.0,
            _ => false,
        };
        if matches {
            Ok(())
        } else {
            Err(format!("modified {key}"))
        }
    }

    fn feed(&mut self, dst: R, value: Signal) -> Rna<()> {
        match value {
            Link(src) if self.verify => {
                let links = dst.links()?;
                if links.len() != 1
                    || links[0].ptr("from_socket")?.0 != src.0
                    || links[0].boolean("is_muted")?
                {
                    return Err("modified link".into());
                }
                self.connections += 1;
                Ok(())
            }
            Link(src) => self.links.exec("new", &[Arg::Ptr(dst), Arg::Ptr(src)]),
            Scalar(v) => self.property(dst, "default_value", Arg::Num(v.into())),
            Rgb([r, g, b]) => self.property(dst, "default_value", Arg::Array(&[r, g, b, 1.])),
        }
    }

    fn input(&mut self, node: R, name: &str, value: Signal) -> Rna<()> {
        self.feed(socket(node, "inputs", name)?, value)
    }

    fn control(&mut self, label: &str, value: Signal) -> Rna<Signal> {
        let kind = if matches!(value, Rgb(_)) {
            "ShaderNodeRGB"
        } else {
            "ShaderNodeValue"
        };
        let n = self.node(kind, label, 0)?;
        let out = n.ptr("outputs")?.at(0)?;
        self.feed(out, value)?;
        Ok(Link(out))
    }

    fn math(&mut self, col: usize, op: &str, operands: &[Signal], clamp: bool) -> Rna<Signal> {
        let n = self.node("ShaderNodeMath", "", col)?;
        self.property(n, "operation", Arg::Str(op))?;
        self.property(n, "use_clamp", Arg::Bool(clamp))?;
        let inputs = n.ptr("inputs")?;
        for (i, &value) in operands.iter().enumerate() {
            self.feed(inputs.at(i)?, value)?;
        }
        output(n, "Value")
    }

    fn mix(&mut self, col: usize, mode: &str, factor: Signal, a: Signal, b: Signal) -> Rna<Signal> {
        let node = self.node("ShaderNodeMix", "", col)?;
        // Mix exposes multiple sockets with the same name. Use the active
        // FLOAT or RGBA bank, including its matching output.
        self.property(node, "clamp_factor", Arg::Bool(true))?;
        let (start, out) = if mode == "FLOAT" {
            self.property(node, "data_type", Arg::Str("FLOAT"))?;
            (2, 0)
        } else {
            self.property(node, "data_type", Arg::Str("RGBA"))?;
            self.property(node, "blend_type", Arg::Str(mode))?;
            (6, 2)
        };
        let ins = node.ptr("inputs")?;
        self.feed(ins.at(0)?, factor)?;
        self.feed(ins.at(start)?, a)?;
        self.feed(ins.at(start + 1)?, b)?;
        Ok(Link(node.ptr("outputs")?.at(out)?))
    }

    fn channel(
        &mut self,
        name: &str,
        value: Option<f32>,
        fallback: f32,
        map: Option<Signal>,
    ) -> Rna<Signal> {
        // -1 selects the texture; an explicit 0 is a real scalar override.
        let knob = self.control(
            name,
            Scalar(value.unwrap_or(if map.is_some() { -1. } else { fallback })),
        )?;
        if let Some(tex) = map {
            let use_map = self.math(2, "LESS_THAN", &[knob, Scalar(0.)], false)?;
            self.mix(5, "FLOAT", use_map, knob, tex)
        } else {
            Ok(knob)
        }
    }

    fn z(&mut self, vector: Signal) -> Rna<Signal> {
        let node = self.node("ShaderNodeSeparateXYZ", "", 2)?;
        self.input(node, "Vector", vector)?;
        output(node, "Z")
    }

    fn shader(&mut self, spec: &Spec, images: &BTreeMap<String, R>) -> Rna<R> {
        let units =
            (crate::handlers::asset::unit_scale_cm(R::context()?.ptr("scene")?) / 100.) as f32;
        let scale = self.control("BA Scale", Scalar(spec.scale.unwrap_or(1.)))?;
        let frequency = self.math(1, "DIVIDE", &[Scalar(units), scale], false)?;
        let geo = self.node("ShaderNodeNewGeometry", "", 1)?;
        let coords = self.node("ShaderNodeTexCoord", "", 1)?;
        let uv = output(coords, "UV")?;
        let scaled = self.node("ShaderNodeVectorMath", "BA World Scale", 2)?;
        self.property(scaled, "operation", Arg::Str("SCALE"))?;
        self.input(scaled, "Vector", output(geo, "Position")?)?;
        self.input(scaled, "Scale", frequency)?;
        let world = output(scaled, "Vector")?;
        let triplanar = spec.projection == Projection::Triplanar;
        let mut maps = BTreeMap::new();
        for (key, label) in [
            ("albedo", "BA Albedo Map"),
            ("roughness", "BA Roughness Map"),
            ("metallic", "BA Metallic Map"),
            ("height", "BA Height Map"),
            ("normal", "BA Normal Map"),
            ("curvature", "BA Curvature Map"),
            ("ao", "BA AO Map"),
        ] {
            let Some(&image) = images.get(key) else {
                continue;
            };
            let n = self.node("ShaderNodeTexImage", label, 3)?;
            self.property(n, "image", Arg::Ptr(image))?;
            self.property(n, "extension", Arg::Str("REPEAT"))?;
            self.property(n, "interpolation", Arg::Str("Linear"))?;
            // Geometry masks are atlas data. Never apply tile scale to them.
            if triplanar && !matches!(key, "curvature" | "ao") {
                self.property(n, "projection", Arg::Str("BOX"))?;
                self.property(n, "projection_blend", Arg::Num(0.25))?;
                self.input(n, "Vector", world)?;
            } else {
                self.property(n, "projection", Arg::Str("FLAT"))?;
                self.input(n, "Vector", uv)?;
            }
            maps.insert(key, output(n, "Color")?);
        }

        let base = self.control(
            "BA Color",
            Rgb(spec.color.unwrap_or(if maps.contains_key("albedo") {
                [1.; 3]
            } else {
                [0.8; 3]
            })),
        )?;
        let tint = self.control("BA Tint", Rgb(spec.tint.unwrap_or([1.; 3])))?;
        let mut color = self.mix(4, "MULTIPLY", Scalar(1.), base, tint)?;
        if let Some(&albedo) = maps.get("albedo") {
            color = self.mix(5, "MULTIPLY", Scalar(1.), albedo, color)?;
        }
        let mut rough = self.channel(
            "BA Roughness",
            spec.roughness,
            0.5,
            maps.get("roughness").copied(),
        )?;
        let mut metal = self.channel(
            "BA Metallic",
            spec.metallic,
            0.,
            maps.get("metallic").copied(),
        )?;
        let wear = self.control("BA Wear", Scalar(spec.wear))?;
        let grime = self.control("BA Grime", Scalar(spec.grime))?;
        let wet = self.control("BA Wetness", Scalar(spec.wetness))?;
        let dust = self.control("BA Dust", Scalar(spec.dust))?;

        // Curvature bakes are signed about 0.5: convex and concave halves
        // drive different effects. Keep the knobs live even without an atlas.
        let curve = if let Some(&curve) = maps.get("curvature") {
            curve
        } else {
            let noise = self.node("ShaderNodeTexNoise", "BA Surface Variation", 3)?;
            self.input(noise, "Vector", world)?;
            self.input(noise, "Scale", Scalar(14.))?;
            self.input(noise, "Detail", Scalar(5.))?;
            output(noise, "Fac")?
        };
        let convex = self.math(4, "MULTIPLY_ADD", &[curve, Scalar(2.), Scalar(-1.)], true)?;
        let cavity = self.math(4, "MULTIPLY_ADD", &[curve, Scalar(-2.), Scalar(1.)], true)?;
        let recess = if let Some(&ao) = maps.get("ao") {
            let occluded = self.math(4, "SUBTRACT", &[Scalar(1.), ao], true)?;
            self.math(5, "MAXIMUM", &[cavity, occluded], true)?
        } else {
            cavity
        };
        let up = self.z(output(geo, "Normal")?)?;
        let up = self.math(4, "MAXIMUM", &[up, Scalar(0.)], true)?;
        let worn = self.math(5, "MULTIPLY", &[wear, convex], true)?;
        let dirty = self.math(6, "MULTIPLY", &[grime, recess], true)?;
        let powder = self.math(6, "MULTIPLY", &[dust, up], true)?;

        color = self.mix(6, "MIX", worn, color, Rgb([0.62, 0.57, 0.49]))?;
        rough = self.mix(6, "FLOAT", worn, rough, Scalar(0.32))?;
        color = self.mix(7, "MIX", dirty, color, Rgb([0.045, 0.028, 0.016]))?;
        rough = self.mix(7, "FLOAT", dirty, rough, Scalar(0.85))?;
        metal = self.mix(7, "FLOAT", dirty, metal, Scalar(0.))?;
        color = self.mix(8, "MULTIPLY", wet, color, Rgb([0.56; 3]))?;
        rough = self.mix(8, "FLOAT", wet, rough, Scalar(0.09))?;
        color = self.mix(9, "MIX", powder, color, Rgb([0.48, 0.40, 0.30]))?;
        rough = self.mix(9, "FLOAT", powder, rough, Scalar(0.92))?;
        metal = self.mix(9, "FLOAT", powder, metal, Scalar(0.))?;
        let mut coat = self.mix(9, "FLOAT", powder, wet, Scalar(0.))?;

        let mut col = 10;
        for layer in &spec.layers {
            let mut mask = match layer.mask {
                Mask::Curvature => convex,
                Mask::Cavity => cavity,
                Mask::Ao => *maps.get("ao").ok_or("missing baked AO")?,
                Mask::Height => self.z(output(coords, "Generated")?)?,
                Mask::NormalZ => up,
            };
            if layer.invert {
                mask = self.math(col, "SUBTRACT", &[Scalar(1.), mask], true)?;
            }
            let factor = self.math(col + 1, "MULTIPLY", &[mask, Scalar(layer.strength)], true)?;
            col += 2;
            if let Some(target) = layer.color {
                color = self.mix(col, "MIX", factor, color, Rgb(target))?;
            }
            for (channel, target) in [
                (&mut rough, layer.roughness),
                (&mut metal, layer.metallic),
                (&mut coat, layer.coat),
            ] {
                if let Some(v) = target {
                    *channel = self.mix(col, "FLOAT", factor, *channel, Scalar(v))?;
                }
            }
            col += 1;
        }
        let bsdf = self.node("ShaderNodeBsdfPrincipled", "Principled BSDF", col)?;
        for (name, value) in [
            ("Base Color", color),
            ("Roughness", rough),
            ("Metallic", metal),
            ("Coat Weight", coat),
            ("Alpha", Scalar(1.)),
            ("Emission Strength", Scalar(0.)),
            ("Transmission Weight", Scalar(0.)),
            ("IOR", Scalar(1.5)),
        ] {
            self.input(bsdf, name, value)?;
        }
        // Tangent-space +Y normals are meaningful only in UV space. Never
        // interpret a blended box-projected RGB vector as a tangent normal.
        let normal = if !triplanar && let Some(&rgb) = maps.get("normal") {
            let node = self.node("ShaderNodeNormalMap", "BA OpenGL Normal", 5)?;
            self.property(node, "space", Arg::Str("TANGENT"))?;
            self.property(node, "uv_map", Arg::Str(""))?;
            self.input(node, "Strength", Scalar(1.))?;
            self.input(node, "Color", rgb)?;
            Some(output(node, "Normal")?)
        } else if let Some(&height) = maps.get("height") {
            let distance = self.math(4, "MULTIPLY", &[scale, Scalar(0.006 / units)], false)?;
            let node = self.node("ShaderNodeBump", "BA Height Bump", 5)?;
            self.property(node, "invert", Arg::Bool(false))?;
            self.input(node, "Height", height)?;
            self.input(node, "Distance", distance)?;
            self.input(node, "Strength", Scalar(0.55))?;
            Some(output(node, "Normal")?)
        } else {
            None
        };
        if let Some(normal) = normal {
            self.input(bsdf, "Normal", normal)?;
            self.input(bsdf, "Coat Normal", normal)?;
        }
        let out = self.node("ShaderNodeOutputMaterial", "Material Output", col + 1)?;
        self.input(out, "Surface", output(bsdf, "BSDF")?)?;
        Ok(out)
    }
}

pub(super) fn build(tree: R, spec: &Spec, images: &BTreeMap<String, R>, repeat: bool) -> Rna<()> {
    let nodes = tree.ptr("nodes")?;
    let old = nodes.items()?;
    let mut graph = Graph {
        verify: repeat,
        connections: 0,
        nodes,
        links: tree.ptr("links")?,
        added: Vec::new(),
        rows: BTreeMap::new(),
    };
    if repeat {
        if let Ok(output) = graph.shader(spec, images)
            && output.boolean("is_active_output")?
            && graph.added.len() == old.len()
            && graph.connections == graph.links.len()?
        {
            return Ok(());
        }
        graph.verify = false;
        graph.added.clear();
    }
    let output = match graph.shader(spec, images) {
        Ok(out) => out,
        Err(err) => {
            for (node, _) in graph.added.into_iter().rev() {
                let _ = nodes.exec("remove", &[Arg::Ptr(node)]);
            }
            return Err(err);
        }
    };
    for node in old {
        nodes.exec("remove", &[Arg::Ptr(node)])?;
    }
    for (node, name) in graph.added {
        node.set_str("name", &name)?;
    }
    output.set_bool("is_active_output", true)
}
