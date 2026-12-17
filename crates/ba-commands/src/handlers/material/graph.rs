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

    fn texture(&mut self, label: &str, image: R, coords: Signal, projected: bool) -> Rna<Signal> {
        let n = self.node("ShaderNodeTexImage", label, 3)?;
        self.property(n, "image", Arg::Ptr(image))?;
        self.property(n, "extension", Arg::Str("REPEAT"))?;
        self.property(n, "interpolation", Arg::Str("Linear"))?;
        if projected {
            self.property(n, "projection", Arg::Str("BOX"))?;
            self.property(n, "projection_blend", Arg::Num(0.25))?;
        } else {
            self.property(n, "projection", Arg::Str("FLAT"))?;
        }
        self.input(n, "Vector", coords)?;
        output(n, "Color")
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
        // The tile carries fine relief. A separate world-space octave varies
        // the finish across repeats without distorting brick courses or weave.
        let variation = self.node("ShaderNodeTexNoise", "BA Surface Variation", 3)?;
        self.input(variation, "Vector", world)?;
        self.input(variation, "Scale", Scalar(1.65))?;
        self.input(variation, "Detail", Scalar(5.))?;
        let cloud = output(variation, "Fac")?;
        let mut sample = world;
        if triplanar
            && spec.images.is_empty()
            && matches!(
                spec.preset.as_deref(),
                Some(
                    "stone"
                        | "wet_asphalt"
                        | "asphalt"
                        | "metal_rusted"
                        | "metal_painted"
                        | "concrete"
                        | "plaster"
                )
            )
        {
            // Nonperiodic coordinate drift for irregular surfaces. All maps
            // sample the same displacement so puddles follow the aggregate.
            let warp = self.node("ShaderNodeVectorMath", "BA Drift", 3)?;
            self.property(warp, "operation", Arg::Str("SCALE"))?;
            self.input(warp, "Vector", output(variation, "Color")?)?;
            self.input(warp, "Scale", Scalar(0.22))?;
            let add = self.node("ShaderNodeVectorMath", "BA Weather Coordinates", 4)?;
            self.property(add, "operation", Arg::Str("ADD"))?;
            let ins = add.ptr("inputs")?;
            self.feed(ins.at(0)?, world)?;
            self.feed(ins.at(1)?, output(warp, "Vector")?)?;
            sample = output(add, "Vector")?;
        }
        // Blend a second registration of the same packed planes in broad,
        // non-periodic islands. Keep the transition narrow to preserve grain.
        // Offsetting masonry by whole bricks keeps every joint aligned.
        let phase = if triplanar
            && spec.images.is_empty()
            && matches!(
                spec.preset.as_deref(),
                Some(
                    "wood"
                        | "brick"
                        | "metal_painted"
                        | "metal_rusted"
                        | "wet_asphalt"
                        | "stone"
                        | "plaster"
                )
            ) {
            let brick = spec.preset.as_deref() == Some("brick");
            let offset = self.node("ShaderNodeVectorMath", "BA Alternate Tile", 4)?;
            self.property(offset, "operation", Arg::Str("MULTIPLY_ADD"))?;
            let ins = offset.ptr("inputs")?;
            self.feed(ins.at(0)?, sample)?;
            self.property(
                ins.at(1)?,
                "default_value",
                Arg::Array(&[if brick { 1. } else { 1.313 }; 3]),
            )?;
            self.property(
                ins.at(2)?,
                "default_value",
                Arg::Array(&[0.375, 0.625, 0.375]),
            )?;
            let mask = self.math(4, "MULTIPLY_ADD", &[cloud, Scalar(12.), Scalar(-5.5)], true)?;
            Some((output(offset, "Vector")?, mask))
        } else {
            None
        };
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
            // Atlas masks never tile. The spare tangent-space normal is
            // editable but unused by box projection; retain its simple input
            // so the material preflight recognizes it as intentionally spare.
            let projected = triplanar && !matches!(key, "curvature" | "ao");
            let vector = if !projected {
                uv
            } else if key == "normal" {
                world
            } else {
                sample
            };
            let mut value = self.texture(label, image, vector, projected)?;
            if let Some((alternate, mask)) = phase
                && !matches!(key, "normal" | "curvature" | "ao")
            {
                let other = self.texture(&format!("{label} Alternate"), image, alternate, true)?;
                value = self.mix(5, "MIX", mask, value, other)?;
            }
            maps.insert(key, value);
        }

        let base = self.control(
            "BA Color",
            Rgb(spec
                .color
                .or(spec.pigment.filter(|_| !maps.contains_key("albedo")))
                .unwrap_or(if maps.contains_key("albedo") {
                    [1.; 3]
                } else {
                    [0.8; 3]
                })),
        )?;
        let tint = self.control("BA Tint", Rgb(spec.tint.unwrap_or([1.; 3])))?;
        let mut color = self.mix(4, "MULTIPLY", Scalar(1.), base, tint)?;
        if let Some(&albedo) = maps.get("albedo") {
            let surface = if let Some(pigment) = spec.pigment {
                // Normalize luminance around the preset's midtone; leave
                // exposed substrate untinted on chipped enamel.
                let gain = match spec.preset.as_deref() {
                    Some("metal_painted") => 15.,
                    Some("wood" | "brick" | "metal_rusted") => 8.,
                    Some("concrete" | "fabric") => 3.5,
                    Some("asphalt" | "wet_asphalt") => 22.,
                    _ => 1.9,
                };
                let value = self.math(4, "MULTIPLY", &[albedo, Scalar(gain)], false)?;
                let finish = self.mix(5, "MULTIPLY", Scalar(1.), Rgb(pigment), value)?;
                if spec.preset.as_deref() == Some("metal_painted") {
                    self.mix(5, "MIX", maps["metallic"], finish, albedo)?
                } else {
                    finish
                }
            } else {
                albedo
            };
            color = self.mix(5, "MULTIPLY", Scalar(1.), surface, color)?;
        }
        if spec.preset.is_some() && triplanar {
            let light = self.math(
                5,
                "MULTIPLY_ADD",
                &[cloud, Scalar(1.25), Scalar(0.375)],
                false,
            )?;
            color = self.mix(5, "MULTIPLY", Scalar(1.), color, light)?;
            if spec.preset.as_deref() == Some("wood") || spec.jointless {
                let island = output(geo, "Random Per Island")?;
                let contrast = if spec.preset.as_deref() == Some("brick") {
                    0.95
                } else {
                    0.46
                };
                let value = self.math(
                    5,
                    "MULTIPLY_ADD",
                    &[island, Scalar(contrast), Scalar(1. - contrast / 2.)],
                    false,
                )?;
                color = self.mix(5, "MULTIPLY", Scalar(1.), color, value)?;
            }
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
            // Pointiness is a Cycles mesh approximation, never an atlas.
            // Break the silhouette with smaller flakes instead of outlining
            // every edge uniformly. Zero pointiness is also the unsupported
            // socket fallback on other renderers.
            let edge = output(geo, "Pointiness")?;
            let valid = self.math(4, "GREATER_THAN", &[edge, Scalar(0.)], false)?;
            let edge = self.mix(4, "FLOAT", valid, Scalar(0.5), edge)?;
            let flake = self.node("ShaderNodeTexNoise", "BA Flakes", 3)?;
            self.input(flake, "Vector", world)?;
            self.input(flake, "Scale", Scalar(48.))?;
            self.input(flake, "Detail", Scalar(4.))?;
            let broken = self.math(
                4,
                "MULTIPLY_ADD",
                &[output(flake, "Fac")?, Scalar(2.), Scalar(-1.)],
                false,
            )?;
            let bias = self.math(4, "MULTIPLY_ADD", &[edge, Scalar(6.), Scalar(-2.5)], false)?;
            self.math(4, "ADD", &[bias, broken], true)?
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

        let enamel = spec.preset.as_deref() == Some("metal_painted");
        let worn = if enamel {
            let chip = self.math(6, "MULTIPLY_ADD", &[worn, Scalar(5.), Scalar(-1.65)], true)?;
            metal = self.mix(6, "FLOAT", chip, metal, Scalar(0.92))?;
            chip
        } else {
            worn
        };
        color = self.mix(
            6,
            "MIX",
            worn,
            color,
            Rgb(if enamel {
                [0.32, 0.28, 0.21]
            } else {
                [0.46, 0.39, 0.31]
            }),
        )?;
        rough = self.mix(6, "FLOAT", worn, rough, Scalar(0.32))?;
        color = self.mix(7, "MIX", dirty, color, Rgb([0.045, 0.028, 0.016]))?;
        rough = self.mix(7, "FLOAT", dirty, rough, Scalar(0.85))?;
        metal = self.mix(7, "FLOAT", dirty, metal, Scalar(0.))?;
        color = self.mix(8, "MULTIPLY", wet, color, Rgb([0.56; 3]))?;
        rough = self.mix(8, "FLOAT", wet, rough, Scalar(0.09))?;
        color = self.mix(9, "MIX", powder, color, Rgb([0.48, 0.40, 0.30]))?;
        rough = self.mix(9, "FLOAT", powder, rough, Scalar(0.92))?;
        metal = self.mix(9, "FLOAT", powder, metal, Scalar(0.))?;
        let sealed = self.math(9, "MAXIMUM", &[wet, Scalar(spec.coat)], true)?;
        let mut coat = self.mix(9, "FLOAT", powder, sealed, Scalar(0.))?;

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
            (
                "Sheen Weight",
                Scalar(if spec.preset.as_deref() == Some("fabric") {
                    0.18
                } else {
                    0.
                }),
            ),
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
            let depth = match spec.preset.as_deref() {
                Some("brick" | "ceramic") if !spec.jointless => 0.018,
                Some("brick" | "concrete" | "plaster" | "fabric") => 0.010,
                Some("metal_brushed" | "wood") => 0.003,
                _ => 0.006,
            };
            let distance = self.math(4, "MULTIPLY", &[scale, Scalar(depth / units)], false)?;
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

pub(super) struct Edit {
    nodes: R,
    old: Vec<R>,
    added: Vec<(R, String)>,
    output: R,
    active: Option<R>,
}
impl Edit {
    pub(super) fn cancel(self) {
        for (node, _) in self.added.into_iter().rev() {
            let _ = self.nodes.exec("remove", &[Arg::Ptr(node)]);
        }
        if let Some(prior) = self.active {
            let _ = prior.set_bool("is_active_output", true);
        }
    }
    pub(super) fn commit(self) -> Rna<()> {
        for node in self.old {
            self.nodes.exec("remove", &[Arg::Ptr(node)])?;
        }
        for (node, name) in self.added {
            node.set_str("name", &name)?;
        }
        self.output.set_bool("is_active_output", true)
    }
}

pub(super) fn stage(
    tree: R,
    spec: &Spec,
    images: &BTreeMap<String, R>,
    repeat: bool,
) -> Rna<Option<Edit>> {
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
            return Ok(None);
        }
        graph.verify = false;
        graph.added.clear();
    }
    let active = old
        .iter()
        .copied()
        .find(|n| n.boolean("is_active_output") == Ok(true));
    let output = match graph.shader(spec, images) {
        Ok(out) => out,
        Err(err) => {
            for (node, _) in graph.added.into_iter().rev() {
                let _ = nodes.exec("remove", &[Arg::Ptr(node)]);
            }
            if let Some(prior) = active {
                let _ = prior.set_bool("is_active_output", true);
            }
            return Err(err);
        }
    };
    Ok(Some(Edit {
        nodes,
        old,
        added: graph.added,
        output,
        active,
    }))
}
