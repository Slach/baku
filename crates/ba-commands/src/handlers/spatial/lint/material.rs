//! Opt-in checks on the active output traversal used by the UV pass.
//! Only owned facts survive the pose. No image loads or RNA on workers.
use super::{Frame, Hit, Key, Mesh, box_corners, box_edges, project_points, uv};
use crate::handlers::asset::{rna::R, shader};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Check {
    pub name: String,
    skip: bool,
    object_texture: Option<String>,
    built_tangent_normal: bool,
    issues: Vec<(&'static str, Value)>,
}

// Match tokens, including CamelCase and Blender's numbered suffixes.
// "Building" is not a UI surface; "Skylight" is not "Sky".
fn role(name: &str, roles: &[&str]) -> bool {
    name.split(|c: char| !c.is_ascii_alphabetic()).any(|word| {
        let mut start = 0;
        let bytes = word.as_bytes();
        for i in 1..=bytes.len() {
            if i == bytes.len()
                || (bytes[i].is_ascii_uppercase()
                    && (bytes[i - 1].is_ascii_lowercase()
                        || bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase)))
            {
                if roles
                    .iter()
                    .any(|role| word[start..i].eq_ignore_ascii_case(role))
                {
                    return true;
                }
                start = i;
            }
        }
        false
    })
}

fn exempt(name: &str) -> bool {
    role(
        name,
        &[
            "glass",
            "emissive",
            "emission",
            "sky",
            "skybox",
            "skydome",
            "ui",
            "hud",
            "clay",
            "backdrop",
            "background",
            "cyclorama",
        ],
    )
}

impl Check {
    pub fn new(name: String) -> Self {
        Self {
            skip: exempt(&name),
            name,
            ..Default::default()
        }
    }

    pub fn applies(&self, object: &str) -> bool {
        !self.skip && !exempt(object)
    }

    fn issue(&mut self, kind: &'static str, hint: &str, mut details: Value) {
        details["fix_hint"] = json!(hint);
        self.issues.push((kind, details));
    }

    pub fn visit(&mut self, node: R, kind: &str, groups: &[R]) -> Result<(), String> {
        if self.skip {
            return Ok(());
        }
        match kind {
            "ShaderNodeEmission"
            | "ShaderNodeBsdfGlass"
            | "ShaderNodeBsdfTransparent"
            | "ShaderNodeBsdfRefraction"
            | "ShaderNodeBackground" => self.skip = true,
            "ShaderNodeBsdfPrincipled" => self.principled(node, groups)?,
            "ShaderNodeNormalMap" => {
                self.built_tangent_normal |= node.string("name")? == "BA OpenGL Normal";
            }
            "ShaderNodeTexImage" | "ShaderNodeTexEnvironment" => {
                let image = node.opt("image")?;
                if image.map(missing_file).transpose()?.unwrap_or(true) {
                    self.issue("missing_image", "Assign, relink or pack the image feeding this shader.",
                        json!({"node":node.string("name")?, "image":image.map(|im| im.string("name")).transpose()?,
                            "filepath":image.map(|im| im.string("filepath")).transpose()?}));
                }
            }
            "ShaderNodeTexNoise"
            | "ShaderNodeTexVoronoi"
            | "ShaderNodeTexWave"
            | "ShaderNodeTexBrick"
            | "ShaderNodeTexChecker"
            | "ShaderNodeTexMagic"
            | "ShaderNodeTexGradient"
            | "ShaderNodeTexGabor"
            | "ShaderNodeTexMusgrave" => {
                if let Some(vector) = shader::input(node, "Vector")
                    && object_coords(vector, groups)
                {
                    self.object_texture = Some(node.string("name")?);
                }
            }
            _ => {}
        }
        Ok(())
    }

    // material.build keeps both packed detail maps editable. Its world
    // projection can't use tangent normals; on UVs a normal supersedes bump.
    // Other disconnected nodes in the same tree still need review.
    fn spare_detail_map(&self, node: R, image: R) -> Result<bool, String> {
        if image.opt("packed_file")?.is_none() {
            return Ok(false);
        }
        Ok(match node.string("name")?.as_str() {
            "BA Normal Map" => {
                node.string("projection")? == "BOX"
                    && shader::input(node, "Vector")
                        .and_then(shader::trace_back)
                        .is_some_and(|f| f.node.string("name").as_deref() == Ok("BA World Scale"))
            }
            "BA Height Map" => self.built_tangent_normal && node.string("projection")? == "FLAT",
            _ => false,
        })
    }

    pub fn disconnected(&mut self, nodes: &[R]) -> Result<(), String> {
        if !self.skip {
            for &node in nodes {
                if shader::node_kind(node) == "ShaderNodeTexImage"
                    && !node.boolean("mute")?
                    && let Some(image) = node.opt("image")?
                    && !shader::sockets(node, "outputs")
                        .into_iter()
                        .any(shader::is_linked)
                    && !self.spare_detail_map(node, image)?
                {
                    self.issue(
                        "unlinked_image",
                        "Connect the image to the surface or remove the unused node.",
                        json!({"node":node.string("name")?, "image":image.string("name")?}),
                    );
                }
            }
        }
        Ok(())
    }

    fn principled(&mut self, node: R, groups: &[R]) -> Result<(), String> {
        let number = |name| shader::input(node, name).and_then(shader::unlinked_num);
        let linked = |name| shader::input(node, name).is_some_and(shader::is_linked);
        if number("Transmission Weight").is_some_and(|x| x > 0.)
            || number("Alpha") == Some(0.)
            || (number("Emission Strength") != Some(0.)
                && (linked("Emission Color")
                    || shader::input(node, "Emission Color")
                        .and_then(shader::default_color)
                        .is_some_and(|rgb| rgb.iter().any(|&x| x > 0.))))
        {
            self.skip = true;
            return Ok(());
        }
        for input in ["Normal", "Roughness"] {
            if let Some(socket) = shader::input(node, input) {
                self.data_maps(socket, groups, input)?;
            }
        }
        if number("Metallic") != Some(0.)
            || number("Transmission Weight") != Some(0.)
            || number("Alpha") != Some(1.)
        {
            return Ok(());
        }
        let name = node.string("name")?;
        if !linked("Base Color")
            && let Some(rgb) = shader::input(node, "Base Color").and_then(shader::default_color)
            && (rgb.iter().all(|&x| x > 0.85) || rgb.iter().all(|&x| x < 0.02))
        {
            self.issue("material_albedo_clipped", "Check dielectric reflectance: all linear RGB channels are above 0.85 or all below 0.02.",
                json!({"node":name,"albedo_linear":rgb}));
        }
        if number("Roughness") == Some(0.5) && !linked("Normal") {
            self.issue(
                "material_default_roughness",
                "Tune the hero surface roughness or drive it with a roughness map.",
                json!({"node":name,"roughness":0.5}),
            );
        }
        if ![
            "Base Color",
            "Roughness",
            "Normal",
            "Coat Normal",
            "Coat Weight",
            "Specular IOR Level",
        ]
        .into_iter()
        .any(linked)
        {
            self.issue(
                "material_no_variation",
                "Add subtle surface variation to base color, roughness or normal if appropriate.",
                json!({"node":name,"unlinked_inputs":["Base Color","Roughness","Normal"]}),
            );
        }
        Ok(())
    }

    // Follow only data-bearing branches. Vector, normal Strength, and
    // the alpha of an sRGB image are not colour data.
    fn data_maps(&mut self, socket: R, groups: &[R], input: &str) -> Result<(), String> {
        let mut pending = vec![(socket, groups.to_vec())];
        let mut seen = HashSet::new();
        while let Some((socket, mut groups)) = pending.pop() {
            let Some(feed) = shader::trace_in(socket, &mut groups) else {
                continue;
            };
            let node = feed.node;
            if !seen.insert(super::mesh::socket_path(feed.socket, &groups))
                || node.boolean("mute")?
            {
                continue;
            }
            match shader::node_kind(node).as_str() {
                "ShaderNodeTexImage" => {
                    if feed.socket.string("name")? == "Color"
                        && let Some(image) = node.opt("image")?
                        && !missing_file(image)?
                        && shader::colorspace_name(&image)?.eq_ignore_ascii_case("sRGB")
                    {
                        self.issue("material_wrong_colorspace","Use Non-Color for data maps; use a separate image datablock if also used for color.",
                            json!({"node":node.string("name")?, "image":image.string("name")?,
                                "input":input,"colorspace":"sRGB","expected":"Non-Color"}));
                    }
                }
                "ShaderNodeNormalMap"
                | "ShaderNodeSeparateColor"
                | "ShaderNodeSeparateRGB"
                | "ShaderNodeSeparateXYZ"
                | "ShaderNodeInvert"
                | "ShaderNodeMapRange" => {
                    if let Some(source) =
                        shader::input(node, "Color").or_else(|| shader::input_at(node, 0))
                    {
                        pending.push((source, groups));
                    }
                }
                // The active float bank of Mix has A and B at 2 and 3.
                // The factor is often a mask unrelated to the data map.
                "ShaderNodeMix" if node.string("data_type")? == "FLOAT" => {
                    for index in [2, 3] {
                        if let Some(source) = shader::input_at(node, index) {
                            pending.push((source, groups.clone()));
                        }
                    }
                }
                "ShaderNodeMath" => pending.extend(
                    shader::sockets(node, "inputs")
                        .into_iter()
                        .filter(|s| shader::is_linked(*s))
                        .map(|s| (s, groups.clone())),
                ),
                _ => {}
            }
        }
        Ok(())
    }
}

fn missing_file(image: R) -> Result<bool, String> {
    if image.string("source")? != "FILE" || image.opt("packed_file")?.is_some() {
        return Ok(false);
    }
    let path = image.string("filepath")?;
    // A library-relative filepath is relative to the library, not this scene.
    if path.starts_with("//") && image.opt("library")?.is_some() {
        return Ok(false);
    }
    Ok(shader::resolved_image_disk_path(&path).is_none_or(|p| !p.is_file()))
}

fn object_coords(mut socket: R, groups: &[R]) -> bool {
    let mut groups = groups.to_vec();
    for _ in 0..32 {
        let Some(feed) = shader::trace_in(socket, &mut groups) else {
            return false;
        };
        if feed.node.boolean("mute").unwrap_or(false) {
            return false;
        }
        match shader::node_kind(feed.node).as_str() {
            "ShaderNodeTexCoord" => {
                return feed.socket.string("name").as_deref() == Ok("Object")
                    && matches!(feed.node.opt("object"), Ok(None));
            }
            "ShaderNodeMapping" => {
                // A deliberate anisotropic mapping may already compensate
                // the object transform. Don't diagnose it as uncompensated.
                let Some(scale) = shader::input(feed.node, "Scale") else {
                    return false;
                };
                if shader::is_linked(scale)
                    || !scale
                        .array("default_value")
                        .is_ok_and(|v| v.windows(2).all(|p| p[0].abs() == p[1].abs()))
                {
                    return false;
                }
                let Some(vector) = shader::input(feed.node, "Vector") else {
                    return false;
                };
                socket = vector;
            }
            _ => return false,
        }
    }
    false
}

#[derive(Default)]
pub(super) struct Preflight {
    pub slots: BTreeMap<usize, Arc<Check>>,
    pub indices: Vec<i32>,
    pub missing_maps: BTreeSet<(String, String)>,
    scale: [f32; 3],
}

impl Preflight {
    pub fn new(world: glam::Mat4) -> Self {
        Self {
            scale: [world.x_axis, world.y_axis, world.z_axis].map(|a| a.truncate().length()),
            ..Default::default()
        }
    }

    pub fn missing(&self) -> Value {
        let mut details =
            json!({"fix_hint":"Unwrap the mesh or select an existing render UV layer."});
        if let Some((material, layer)) = self.missing_maps.first() {
            details["material"] = json!(material);
            if !layer.is_empty() {
                details["uv_map"] = json!(layer);
            }
        }
        details
    }

    pub fn annotate(&self, details: &mut Value, issue: &uv::Issue) {
        let slot = self.indices.get(issue.triangle).copied().unwrap_or(0) as usize;
        if let Some(check) = self.slots.get(&slot) {
            details["material"] = json!(check.name);
            details["fix_hint"] = json!(match issue.kind {
                "uv_anisotropy" =>
                    "Relax or re-unwrap the stretched island at the evaluated scale.",
                "uv_collapsed" => "Unwrap the zero-area UV triangle.",
                "uv_density" => "Match texel density within the chart.",
                _ => "Check whether the UV island is intentionally mirrored.",
            });
        }
    }

    pub fn hits(&self, mesh: &Mesh, frame: &Frame) -> Vec<Hit> {
        let mut hits = vec![];
        let projected = self.slots.len() == 1
            && frame.camera.as_ref().is_some_and(|camera| {
                if !matches!(camera.kind.as_str(), "PERSP" | "ORTHO") {
                    return false;
                }
                let corners = box_corners(mesh.bounds.0.to_array(), mesh.bounds.1.to_array());
                let p = project_points(camera, &corners, &box_edges());
                p.visible_fraction() > 0.8 && p.coverage() >= 0.15
            });
        let min = self.scale.into_iter().fold(f32::INFINITY, f32::min);
        let max = self.scale.into_iter().fold(0., f32::max);
        let mut seen = HashSet::new();
        for check in self.slots.values() {
            if !seen.insert(&check.name) {
                continue;
            }
            let hero = projected || role(&mesh.name, &["hero"]) || role(&check.name, &["hero"]);
            let mut add = |kind: &str, value: f64, mut details: Value| {
                let id = json!([
                    check.name,
                    details["node"],
                    details["image"],
                    details["input"]
                ])
                .to_string();
                details["material"] = json!(check.name);
                hits.push(Hit {
                    samples: 1,
                    key: Key {
                        frame: frame.frame,
                        objects: vec![mesh.name.clone()],
                        kind: kind.into(),
                        triangle: None,
                        layer: Some(id),
                    },
                    error: matches!(kind, "missing_image" | "material_wrong_colorspace"),
                    value,
                    bounds: mesh.bounds,
                    probes: vec![],
                    details,
                });
            };
            for (kind, details) in &check.issues {
                if hero
                    || !matches!(
                        *kind,
                        "material_default_roughness" | "material_no_variation"
                    )
                {
                    add(kind, 1., details.clone());
                }
            }
            if let Some(node) = &check.object_texture
                && min > 0.
                && max.is_finite()
                && max > min * 1.01
            {
                let ratio = f64::from(max) / f64::from(min);
                add(
                    "material_nonuniform_scale",
                    ratio,
                    json!({"node":node,"scale":self.scale,"ratio":ratio,
                    "fix_hint":"Apply nonuniform scale or compensate the Object coordinates in Mapping."}),
                );
            }
        }
        hits
    }
}
