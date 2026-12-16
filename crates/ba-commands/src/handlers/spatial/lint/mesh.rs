use super::geometry::{Bounds, Surface, Tri};
use super::{Frame, parallel_mut, uv};
use crate::handlers::asset::{Handles, rna::R, shader, unit_scale_cm};
use ba_protocol::{CommandError, ErrorCode};
use glam::{DVec2, DVec3};
use std::{
    collections::{BTreeSet, HashSet},
    sync::{Arc, OnceLock},
};

pub(super) struct Mesh {
    pub name: String,
    // Index in the immutable sweep selection. Only set on a verified cache entry.
    pub static_id: Option<usize>,
    pub bounds: Bounds,
    pub animated: bool,
    pub signature: blake3::Hash,
    pub missing: bool,
    pub issues: Vec<(Option<String>, Vec<uv::Issue>)>,
    points: Vec<DVec3>,
    pub faces: Vec<[usize; 3]>,
    quad_first: Vec<bool>,
    surface: OnceLock<Surface>,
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
}

struct Pending {
    mesh: Mesh,
    corners: Vec<i32>,
    layers: Vec<(Option<String>, Vec<f32>)>,
    reflected: bool,
}

impl Pending {
    fn read(
        name: &str,
        object: R,
        evaluated: R,
        mesh: R,
        world: glam::Mat4,
        comparing: bool,
    ) -> Result<Option<Self>, String> {
        mesh.invoke("calc_loop_triangles")?;
        let corners = mesh.ptr("loop_triangles")?.ints("loops", 3)?;
        if corners.is_empty() {
            return Ok(None);
        }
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
        let mut out = Mesh {
            static_id: None,
            name: name.into(),
            bounds: Bounds::of(&points),
            points,
            faces,
            animated: animated(object)?,
            signature: hasher.finalize(),
            quad_first: vec![],
            surface: OnceLock::new(),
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
        let mut layers = Vec::with_capacity(check.len());
        for (name, layer) in check {
            layers.push((name, layer.ptr("uv")?.floats("vector", 2)?));
        }
        if comparing && !layers.is_empty() {
            // Blender emits n-2 consecutive loop triangles per polygon.
            out.quad_first.reserve(out.faces.len());
            for n in mesh.ptr("polygons")?.ints("loop_total", 1)? {
                out.quad_first
                    .extend((2..n).map(|corner| n == 4 && corner == 2));
            }
        }
        Ok(Some(Self {
            mesh: out,
            corners,
            layers,
            reflected: world.determinant() < 0.,
        }))
    }

    // No RNA handles cross into worker threads.
    fn analyze(&mut self, compact: bool) {
        let out = &mut self.mesh;
        for (name, uv) in self.layers.drain(..) {
            let mut issues = vec![];
            let corners = self.corners.as_chunks::<3>().0;
            uv::analyze(
                corners.len(),
                |i| {
                    let tex = corners[i].map(|j| {
                        let k = j as usize * 2;
                        DVec2::new(uv[k] as f64, uv[k + 1] as f64)
                    });
                    (out.triangle(i), tex)
                },
                |issue| issues.push(issue),
            );
            if !issues.is_empty() {
                if compact {
                    uv::compact(&mut issues);
                }
                out.issues.push((name, issues));
            }
        }
        // A reflected object transform reverses world winding, not the
        // authored solid. Preserve loop order until after the UV checks.
        if self.reflected {
            for face in &mut out.faces {
                face.swap(1, 2);
            }
        }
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

// The mesh digest can be reused without copying its buffers only if there
// is no path for frame evaluation to edit those buffers or UV requirements.
// Never infer immutability from equal bounds or two identical poses.
fn immutable(ob: R) -> Result<bool, String> {
    if ob.opt("parent")?.is_some()
        || ob.ptr("modifiers")?.len()? != 0
        || ob.opt("rigid_body")?.is_some()
        || ob.ptr("data")?.opt("shape_keys")?.is_some()
        || animated(ob)?
    {
        return Ok(false);
    }
    for slot in ob.ptr("material_slots")?.items()? {
        if let Some(mat) = slot.opt("material")?
            && (has_animation(mat)?
                || match mat.opt("node_tree")? {
                    Some(tree) => has_animation(tree)?,
                    None => false,
                })
        {
            return Ok(false);
        }
    }
    Ok(true)
}

#[derive(PartialEq)]
struct Stamp {
    data: i32,
    world: [u32; 16],
    vertices: usize,
    loops: usize,
    polygons: usize,
    layers: usize,
}

impl Stamp {
    fn read(ob: R, mesh: R, world: glam::Mat4) -> Result<Self, String> {
        Ok(Self {
            data: ob.ptr("data")?.int("session_uid")?,
            world: world.to_cols_array().map(f32::to_bits),
            vertices: mesh.ptr("vertices")?.len()?,
            loops: mesh.ptr("loops")?.len()?,
            polygons: mesh.ptr("polygons")?.len()?,
            layers: mesh.ptr("uv_layers")?.len()?,
        })
    }
}

struct Source {
    name: String,
    object: R,
    immutable: bool,
    cached: Option<(Stamp, Arc<Mesh>)>,
}

pub(super) struct Sweep {
    scene: R,
    original: (i32, f32),
    camera: Option<R>,
    restore: bool,
    sources: Vec<Source>,
}

impl Sweep {
    pub fn select(&mut self, frame: &Frame, multiple: bool) -> Result<(), String> {
        let objects = self.scene.ptr("objects")?;
        for obj in frame.objects.iter().filter(|o| o.kind == "MESH") {
            let object = objects
                .named(&obj.name)?
                .ok_or_else(|| format!("Missing mesh {}", obj.name))?;
            self.sources.push(Source {
                name: obj.name.clone(),
                object,
                immutable: multiple && immutable(object)?,
                cached: None,
            });
        }
        self.sources.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    pub fn seek(&mut self, frame: i64) -> Result<(), String> {
        if !self.restore && (frame as i32, 0.) == self.original {
            return Ok(());
        }
        self.restore = true;
        self.scene.frame_set(frame as i32, 0.)
    }

    fn finish(&mut self) -> Result<(), String> {
        if self.restore {
            let result = self.scene.frame_set(self.original.0, self.original.1);
            let camera = self.scene.opt("camera")?;
            if camera.map(|c| c.0) != self.camera.map(|c| c.0) {
                self.scene.set_ptr("camera", self.camera)?;
            }
            result?;
            self.restore = false;
        }
        Ok(())
    }

    pub fn read(
        &mut self,
        comparing: bool,
        compact: bool,
    ) -> Result<(Vec<Arc<Mesh>>, f64), String> {
        let graph = R::context()?.call("evaluated_depsgraph_get", &[])?;
        let mut meshes = Vec::with_capacity(self.sources.len());
        let mut pending = vec![];
        for (id, src) in self.sources.iter().enumerate() {
            let evaluated = src.object.call("evaluated_get", &[graph])?;
            if evaluated.boolean("hide_render")? || !evaluated.boolean("visible_camera")? {
                continue;
            }
            let mesh = evaluated.ptr("data")?;
            let world = evaluated.matrix("matrix_world")?;
            let stamp = src
                .immutable
                .then(|| Stamp::read(src.object, mesh, world))
                .transpose()?;
            if let Some((old, cached)) = &src.cached
                && Some(old) == stamp.as_ref()
            {
                meshes.push(Arc::clone(cached));
                continue;
            }
            if let Some(data) =
                Pending::read(&src.name, src.object, evaluated, mesh, world, comparing)?
            {
                pending.push((id, stamp, data));
            }
        }
        let total = pending
            .iter()
            .map(|(_, _, p)| p.mesh.faces.len())
            .sum::<usize>();
        // A large single layer parallelizes its own triangles. Do not nest
        // another set of workers for a batch containing such layers.
        let grain = if total >= 16384 && pending.iter().all(|(_, _, p)| p.mesh.faces.len() <= 16384)
        {
            1
        } else {
            usize::MAX
        };
        parallel_mut(&mut pending, grain, |_, (_, _, p)| p.analyze(compact));
        for (id, stamp, mut data) in pending {
            // If an unexpected transform or topology change is seen, do
            // not reuse the old pair id for a different signature.
            if let Some(stamp) = stamp
                && self.sources[id].cached.is_none()
            {
                data.mesh.static_id = Some(id);
                let mesh = Arc::new(data.mesh);
                self.sources[id].cached = Some((stamp, Arc::clone(&mesh)));
                meshes.push(mesh);
            } else {
                meshes.push(Arc::new(data.mesh));
            }
        }
        meshes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok((meshes, unit_scale_cm(self.scene) * 10.))
    }
}

impl Drop for Sweep {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

pub(super) fn failed(e: String) -> CommandError {
    CommandError::new(ErrorCode::BlenderError, format!("Lint: {e}"))
}

pub(super) fn with_sweep(
    scan: impl FnOnce(&mut Sweep) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    let _handles = Handles::acquire().map_err(failed)?;
    let scene = R::context().and_then(|c| c.ptr("scene")).map_err(failed)?;
    let mut sweep = Sweep {
        scene,
        original: (
            scene.int("frame_current").map_err(failed)?,
            scene.num("frame_subframe").map_err(failed)?,
        ),
        camera: scene.opt("camera").map_err(failed)?,
        restore: false,
        sources: vec![],
    };
    let result = scan(&mut sweep);
    sweep.finish().map_err(failed)?;
    result
}
