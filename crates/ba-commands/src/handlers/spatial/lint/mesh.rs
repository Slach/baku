use super::geometry::{Bounds, Surface, Tri};
use super::{Frame, uv};
use crate::handlers::asset::{Handles, rna::R, shader, unit_scale_cm};
use glam::{DVec2, DVec3};
use std::cell::OnceCell;

pub(super) struct Mesh {
    pub name: String,
    pub bounds: Bounds,
    pub animated: bool,
    pub signature: blake3::Hash,
    pub missing: bool,
    pub issues: Vec<uv::Issue>,
    points: Vec<DVec3>,
    faces: Vec<[usize; 3]>,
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

    fn read(name: &str, object: R, graph: R) -> Result<Option<Self>, String> {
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
            surface: OnceCell::new(),
            missing: false,
            issues: vec![],
        };
        if let Some(layer) = mesh.ptr("uv_layers")?.opt("active")? {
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
            out.issues = issues;
        } else {
            out.missing = needs_uv(evaluated, mesh)?;
        }
        Ok(Some(out))
    }
}

// Single-pose hint. For a sweep we compare the actual evaluated coordinates.
fn animated(mut ob: R) -> Result<bool, String> {
    if let Some(keys) = ob.ptr("data")?.opt("shape_keys")?
        && keys.opt("animation_data")?.is_some()
    {
        return Ok(true);
    }
    loop {
        if ob.opt("animation_data")?.is_some() || ob.ptr("constraints")?.len()? > 0 {
            return Ok(true);
        }
        for m in ob.ptr("modifiers")?.items()? {
            if matches!(
                m.string("type")?.as_str(),
                "ARMATURE" | "CLOTH" | "MESH_CACHE" | "MESH_SEQUENCE_CACHE" | "SOFT_BODY"
            ) {
                return Ok(true);
            }
        }
        let Some(parent) = ob.opt("parent")? else {
            return Ok(false);
        };
        ob = parent;
    }
}

// An image node on the active shader path uses the default UV when its
// Vector input is unconnected. Generated/object mapping doesn't require UVs.
fn needs_uv(ob: R, mesh: R) -> Result<bool, String> {
    let slots = ob.ptr("material_slots")?;
    if slots.len()? == 0 {
        return Ok(false);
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
                && (!shader::is_linked(v)
                    || shader::find_back(v, "ShaderNodeUVMap").is_some()
                    || shader::trace_back(v).is_some_and(|f| {
                        shader::node_kind(f.node) == "ShaderNodeTexCoord"
                            && f.socket.string("name").as_deref() == Ok("UV")
                    }))
            {
                return Ok(true);
            }
            pending.extend(shader::sockets(node, "inputs"));
        }
    }
    Ok(false)
}

struct FrameGuard(R, i32, f32, bool);
impl Drop for FrameGuard {
    fn drop(&mut self) {
        if self.3 {
            let _ = self.0.frame_set(self.1, self.2);
        }
    }
}

// Release the entire RNA table between frames. No evaluated pointer survives
// a depsgraph update; the native spatial queries below own their frame scopes.
pub(super) fn read(frame: &Frame) -> Result<(Vec<Mesh>, f64), String> {
    let _handles = Handles::acquire()?;
    let context = R::context()?;
    let scene = context.ptr("scene")?;
    let current = scene.int("frame_current")?;
    let sub = scene.num("frame_subframe")?;
    let guard = if i64::from(current) != frame.frame || sub != 0. {
        let guard = FrameGuard(scene, current, sub, true);
        scene.frame_set(frame.frame as i32, 0.)?;
        Some(guard)
    } else {
        None
    };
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
        if let Some(mesh) = Mesh::read(&obj.name, ob, graph)? {
            meshes.push(mesh);
        }
    }
    meshes.sort_by(|a, b| a.name.cmp(&b.name));
    let mm = unit_scale_cm(scene) * 10.;
    if let Some(mut guard) = guard {
        scene.frame_set(current, sub)?;
        guard.3 = false;
    }
    Ok((meshes, mm))
}
