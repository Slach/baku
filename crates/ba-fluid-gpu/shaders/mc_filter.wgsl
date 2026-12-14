// Indexed Taubin passes, between MC extraction and host contact projection.
// Reuse MC's bindings, indirect cell count and (now dead) edge table. Each
// phase is a separate dispatch. No adjacent invocations update positions
// while the triangle pass is reading them.
struct Surface {
  grid_dims: vec4<u32>,
  domain_min_dx: vec4<f32>,
};

struct Vertex {
  pos: vec4<f32>,
  velocity: vec4<f32>,
};

struct Ring {
  x: atomic<i32>,
  y: atomic<i32>,
  z: atomic<i32>,
  degree: atomic<i32>,
};

@group(0) @binding(0) var<uniform> params: Surface;
@group(0) @binding(5) var<storage, read_write> vertices: array<Vertex>;
@group(0) @binding(6) var<storage, read_write> indices: array<u32>;
@group(0) @binding(7) var<storage, read_write> counts: array<u32>;
@group(0) @binding(8) var<storage, read_write> rings: array<Ring>;

// Work in local offsets, not world coordinates. The accumulation is
// independent of triangle execution order. Each edge belongs to at most
// four cubes of five triangles each: a signed 32-bit sum has room for
// >400 cell widths per incident triangle even at that upper bound.
const UNITS = 262144.0;

fn first(gid: vec3<u32>) -> u32 {
  // mc_dispatch.wgsl packs full 65535-group rows before splitting over Y.
  return gid.x + gid.y * (65535u * 128u);
}

fn skip(i: u32) -> bool {
  // Pathologically fragmented fields can have more edges than scratch
  // slots. Leave the entire filter to the host in this case.
  return i >= counts[2] || counts[5] != 0u || counts[0] > arrayLength(&rings);
}

@compute @workgroup_size(128)
fn clear_rings(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = first(gid);
  if (skip(i)) { return; }
  for (var v = i; v < counts[0]; v += counts[2]) {
    atomicStore(&rings[v].x, 0);
    atomicStore(&rings[v].y, 0);
    atomicStore(&rings[v].z, 0);
    atomicStore(&rings[v].degree, 0);
  }
}

fn edge(a: u32, b: u32) {
  let delta = vertices[b].pos.xyz - vertices[a].pos.xyz;
  let d = vec3<i32>(round(delta * (UNITS / params.domain_min_dx.w)));
  atomicAdd(&rings[a].x, d.x);
  atomicAdd(&rings[a].y, d.y);
  atomicAdd(&rings[a].z, d.z);
  atomicAdd(&rings[a].degree, 1);
}

@compute @workgroup_size(128)
fn gather_rings(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = first(gid);
  if (skip(i)) { return; }
  // One directed occurrence per neighbour on a closed, oriented surface.
  for (var t = i; t < counts[1]; t += counts[2]) {
    let a = indices[3u * t];
    let b = indices[3u * t + 1u];
    let c = indices[3u * t + 2u];
    edge(a, b);
    edge(b, c);
    edge(c, a);
  }
}

fn apply(i: u32, factor: f32) {
  if (skip(i)) { return; }
  for (var v = i; v < counts[0]; v += counts[2]) {
    // Reset in place for the next gather.
    let n = atomicExchange(&rings[v].degree, 0);
    let offset = vec3<f32>(f32(atomicExchange(&rings[v].x, 0)),
                           f32(atomicExchange(&rings[v].y, 0)),
                           f32(atomicExchange(&rings[v].z, 0)));
    let scale = factor * params.domain_min_dx.w / (UNITS * f32(max(n, 1)));
    let p = vertices[v].pos;
    vertices[v].pos = vec4<f32>(p.xyz + scale * offset, p.w);
  }
}

@compute @workgroup_size(128)
fn shrink_rings(@builtin(global_invocation_id) gid: vec3<u32>) {
  apply(first(gid), 0.5);
}

@compute @workgroup_size(128)
fn expand_rings(@builtin(global_invocation_id) gid: vec3<u32>) {
  apply(first(gid), -0.53);
}
