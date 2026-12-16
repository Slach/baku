use super::geometry::{Bounds, Surface, Tri};
use super::{Frame, uv};
use crate::handlers::asset::{Handles, rna::R, shader, unit_scale_cm};
use ba_protocol::{CommandError, ErrorCode};
use glam::{DVec2, DVec3};
use std::{
    cell::OnceCell,
    collections::{BTreeSet, HashSet},
};

pub(super) struct Mesh {
    pub name: String,
    pub bounds: Bounds,
    pub animated: bool,
    pub signature: blake3::Hash,
    pub missing: bool,
    pub issues: Vec<(Option<String>, Vec<uv::Issue>)>,
    points: Vec<DVec3>,
    pub faces: Vec<[usize; 3]>,
    quad_first: Vec<bool>,
    surface: OnceCell<Surface>,
}

impl Mesh {
    pub fn surface(&self) -> &Surface {
        self.surface
            .get_or_init(|| Surface::new(&self.points, &self.faces))
    }

    pub fn triangle(&self, i: usize) -> Tri {
        self.faces[i].map(|j| self.points[j])
    }

    // Only a real quad can swap its diagonal on a cyclic loop rotation.
    // Never pair two independent triangular polygons that happen to share an edge.
    pub fn other_diagonal(&self, i: usize) -> Option<[[usize; 3]; 2]> {
        let first = if *self.quad_first.get(i)? {
            i
        } else {
            i.checked_sub(1)?
        };
        if !self.quad_first[first] {
            return None;
        }
        let [a, b] = [self.faces[first], *self.faces.get(first + 1)?];
        let u = a.into_iter().find(|j| !b.contains(j))?;
        let v = b.into_iter().find(|j| !a.contains(j))?;
        let mut common = a.into_iter().filter(|j| b.contains(j));
        Some([[u, v, common.next()?], [u, v, common.next()?]])
    }

    fn read(name: &str, object: R, graph: R, comparing: bool) -> Result<Option<Self>, String> {
        let evaluated = object.call("evaluated_get", &[graph])?;
        if evaluated.boolean("hide_render")? || !evaluated.boolean("visible_camera")? {
            return Ok(None);
        }
        let mesh = evaluated.ptr("data")?;
        mesh.invoke("calc_loop_triangles")?;
        let corners = mesh.ptr("loop_triangles")?.ints("loops", 3)?;
        if corners.is_empty() {
            return Ok(None);
        }
        let world = evaluated.matrix("matrix_world")?;
        let coords = mesh.ptr("vertices")?.floats("co", 3)?;
        let indices = mesh.ptr("loops")?.ints("vertex_index", 1)?;
        let points: Vec<_> = coords
            .as_chunks::<3>()
            .0
            .iter()
            .map(|v| {
                world
                    .as_dmat4()
                    .transform_point3(glam::Vec3::from_slice(v).as_dvec3())
            })
            .collect();
        let faces: Vec<_> = corners
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| std::array::from_fn(|i| indices[t[i] as usize] as usize))
            .collect();
        let mut hasher = blake3::Hasher::new();
        hasher.update(bytemuck::cast_slice(&world.to_cols_array()));
        hasher.update(bytemuck::cast_slice(&coords));
        hasher.update(bytemuck::cast_slice(&indices));
        hasher.update(bytemuck::cast_slice(&corners));
        let mut out = Self {
            name: name.into(),
            bounds: Bounds::of(&points),
            points,
            faces,
            animated: animated(object)?,
            signature: hasher.finalize(),
            quad_first: vec![],
            surface: OnceCell::new(),
            missing: false,
            issues: vec![],
        };
        let layers = mesh.ptr("uv_layers")?;
        let active = layers.opt("active")?;
        let required = required_uvs(evaluated, mesh)?;
        out.missing = required.contains("") && active.is_none();
        let mut check = vec![];
        if let Some(layer) = active {
            check.push((None, layer));
        }
        for name in required.into_iter().filter(|s| !s.is_empty()) {
            match layers.named(&name)? {
                None => out.missing = true,
                Some(layer) if Some(layer.0) != active.map(|a| a.0) => {
                    check.push((Some(name), layer))
                }
                _ => {}
            }
        }
        for (name, layer) in check {
            let uv = layer.ptr("uv")?.floats("vector", 2)?;
            let mut issues = vec![];
            uv::analyze(
                corners.as_chunks::<3>().0.iter().enumerate().map(|(i, t)| {
                    let tex = std::array::from_fn(|j| {
                        let k = t[j] as usize * 2;
                        DVec2::new(uv[k] as f64, uv[k + 1] as f64)
                    });
                    (out.triangle(i), tex)
                }),
                |issue| issues.push(issue),
            );
            if !issues.is_empty() {
                out.issues.push((name, issues));
            }
        }
        if comparing && !out.issues.is_empty() {
            // Blender emits n-2 consecutive loop triangles per polygon.
            out.quad_first.reserve(out.faces.len());
            for n in mesh.ptr("polygons")?.ints("loop_total", 1)? {
                out.quad_first
                    .extend((2..n).map(|corner| n == 4 && corner == 2));
            }
        }
        // A reflected object transform reverses world winding, not the
        // authored solid. Preserve loop order until after the UV checks.
        if world.determinant() < 0. {
            for face in &mut out.faces {
                face.swap(1, 2);
            }
        }
        Ok(Some(out))
    }
}

fn has_animation(id: R) -> Result<bool, String> {
    let Some(data) = id.opt("animation_data")? else {
        return Ok(false);
    };
    Ok(data.opt("action")?.is_some()
        || data.ptr("drivers")?.len()? > 0
        || data.ptr("nla_tracks")?.len()? > 0)
}

// Single-pose hint. Follow dependencies, including parents of modifier
// targets, without looping on mutually constrained objects.
fn animated(ob: R) -> Result<bool, String> {
    let mut pending = vec![ob];
    let mut seen = HashSet::new();
    while let Some(ob) = pending.pop() {
        if !seen.insert(ob.0.to_bits()) {
            continue;
        }
        if has_animation(ob)? || ob.ptr("constraints")?.len()? > 0 {
            return Ok(true);
        }
        if let Some(data) = ob.opt("data")? {
            if has_animation(data)? {
                return Ok(true);
            }
            if matches!(ob.string("type")?.as_str(), "MESH" | "CURVE" | "LATTICE")
                && let Some(keys) = data.opt("shape_keys")?
                && has_animation(keys)?
            {
                return Ok(true);
            }
        }
        pending.extend(ob.opt("parent")?);
        for m in ob.ptr("modifiers")?.items()? {
            if !m.boolean("show_render")? || !m.boolean("show_viewport")? {
                continue;
            }
            match m.string("type")?.as_str() {
                "CLOTH" | "SOFT_BODY" | "WAVE" | "OCEAN" => return Ok(true),
                "NODES" if m.opt("node_group")?.is_some() => return Ok(true),
                "MESH_CACHE" if !m.string("filepath")?.is_empty() => return Ok(true),
                "MESH_SEQUENCE_CACHE" if m.opt("cache_file")?.is_some() => return Ok(true),
                "ARMATURE" | "LATTICE" | "CURVE" => pending.extend(m.opt("object")?),
                "HOOK" if m.num("strength")? != 0. => pending.extend(m.opt("object")?),
                "MESH_DEFORM" if m.boolean("is_bound")? => pending.extend(m.opt("object")?),
                "SURFACE_DEFORM" if m.boolean("is_bound")? => pending.extend(m.opt("target")?),
                "SHRINKWRAP" => {
                    pending.extend(m.opt("target")?);
                    pending.extend(m.opt("auxiliary_target")?);
                }
                "SIMPLE_DEFORM" => pending.extend(m.opt("origin")?),
                "WARP" if m.opt("object_from")?.is_some() && m.opt("object_to")?.is_some() => {
                    pending.extend(m.opt("object_from")?);
                    pending.extend(m.opt("object_to")?);
                }
                _ => {}
            }
        }
    }
    Ok(false)
}

// The empty name denotes the default UV. Track sockets, not just nodes:
// Generated and UV may both come from the same Texture Coordinate node.
fn vector_sources(vector: R, required: &mut BTreeSet<String>) -> Result<(), String> {
    if !shader::is_linked(vector) {
        required.insert(String::new());
        return Ok(());
    }
    let mut pending = vec![vector];
    let mut seen = HashSet::new();
    while let Some(input) = pending.pop() {
        let Some(feed) = shader::trace_back(input) else {
            continue;
        };
        if !seen.insert(feed.socket.0.to_bits()) {
            continue;
        }
        match shader::node_kind(feed.node).as_str() {
            "ShaderNodeUVMap" => {
                required.insert(feed.node.string("uv_map")?);
            }
            "ShaderNodeTexCoord" => {
                if feed.socket.string("name")? == "UV" {
                    required.insert(String::new());
                }
            }
            _ => pending.extend(
                shader::sockets(feed.node, "inputs")
                    .into_iter()
                    .filter(|&s| shader::is_linked(s) && shader::sock_type(s) != "SHADER"),
            ),
        }
    }
    Ok(())
}

fn required_uvs(ob: R, mesh: R) -> Result<BTreeSet<String>, String> {
    let mut required = BTreeSet::new();
    let slots = ob.ptr("material_slots")?;
    if slots.len()? == 0 {
        return Ok(required);
    }
    let used = mesh.ptr("polygons")?.ints("material_index", 1)?;
    for (i, slot) in slots.items()?.into_iter().enumerate() {
        if !used.contains(&(i as i32)) {
            continue;
        }
        let Some(mat) = slot.opt("material")? else {
            continue;
        };
        let Some(tree) = mat.opt("node_tree")? else {
            continue;
        };
        let mut pending: Vec<_> = shader::sockets(tree, "nodes")
            .into_iter()
            .filter(|&n| {
                shader::node_kind(n) == "ShaderNodeOutputMaterial"
                    && n.boolean("is_active_output").unwrap_or(false)
            })
            .flat_map(|n| shader::sockets(n, "inputs"))
            .collect();
        let mut seen = std::collections::HashSet::new();
        while let Some(socket) = pending.pop() {
            let Some(feed) = shader::trace_back(socket) else {
                continue;
            };
            let node = feed.node;
            if !seen.insert(node.0.to_bits()) || node.boolean("mute").unwrap_or(false) {
                continue;
            }
            if shader::node_kind(node) == "ShaderNodeTexImage"
                && node.opt("image")?.is_some()
                && let Some(v) = shader::input(node, "Vector")
            {
                vector_sources(v, &mut required)?;
            }
            pending.extend(shader::sockets(node, "inputs"));
        }
    }
    Ok(required)
}

struct FrameGuard(R, i32, f32, bool);
impl Drop for FrameGuard {
    fn drop(&mut self) {
        if self.3 {
            let _ = self.0.frame_set(self.1, self.2);
        }
    }
}

// Keep the same evaluated pose through the native depth probes, which use
// the current frame. Only the scene handle survives the mesh copy.
pub(super) fn with_frame(
    frame: &Frame,
    comparing: bool,
    scan: impl FnOnce((Vec<Mesh>, f64)) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    let failed = |e: String| {
        CommandError::new(
            ErrorCode::BlenderError,
            format!("Lint frame {}: {e}", frame.frame),
        )
    };
    let _handles = Handles::acquire().map_err(failed)?;
    let scene = R::context().and_then(|c| c.ptr("scene")).map_err(failed)?;
    let current = scene.int("frame_current").map_err(failed)?;
    let sub = scene.num("frame_subframe").map_err(failed)?;
    let mut guard = FrameGuard(
        scene,
        current,
        sub,
        i64::from(current) != frame.frame || sub != 0.,
    );
    if guard.3 {
        scene.frame_set(frame.frame as i32, 0.).map_err(failed)?;
    }
    let result = scan(read(frame, scene, comparing).map_err(failed)?);
    if guard.3 {
        scene.frame_set(current, sub).map_err(failed)?;
        guard.3 = false;
    }
    result
}

fn read(frame: &Frame, scene: R, comparing: bool) -> Result<(Vec<Mesh>, f64), String> {
    let context = R::context()?;
    let graph = context.call("evaluated_depsgraph_get", &[])?;
    let objects = scene.ptr("objects")?;
    let mut meshes = vec![];
    for obj in &frame.objects {
        if obj.kind != "MESH" {
            continue;
        }
        let ob = objects
            .named(&obj.name)?
            .ok_or_else(|| format!("Missing mesh {}", obj.name))?;
        if let Some(mesh) = Mesh::read(&obj.name, ob, graph, comparing)? {
            meshes.push(mesh);
        }
    }
    meshes.sort_by(|a, b| a.name.cmp(&b.name));
    let mm = unit_scale_cm(scene) * 10.;
    Ok((meshes, mm))
}
