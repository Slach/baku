// collider_sdf.wgsl
// GPU narrow-band obstacle SDF + moving-collider velocity & wall-material ABI voxelization.
//
// Standalone WGSL 1.0 (portable across Vulkan / Metal / DX12).
// No vendor extensions, no #include, no 64-bit integers, no float atomics.
//
// For every voxel center p = origin + (i + 0.5) * dx in the fluid domain:
//   * exact signed distance (negative inside) to the UNION of analytic collider primitives
//   * outward unit normal n at the closest surface point
//   * rigid-body surface velocity v = v_lin + omega x (p - center)
//   * packed wall-material flags & overrides in obs_vel.w (bitcast<f32>(u32)):
//       bit 0      : has_wall (1 = collider wrote this cell)
//       bit 1      : sticky (1 = sticky wall, 0 = non-sticky)
//       bit 2      : has_adhesion_override (vel_lin.w >= 0)
//       bit 3      : has_friction_override (vel_ang_adh.w >= 0)
//       bits 4..16 : 13-bit adhesion override * 20.0  (0..409.55)
//       bits 17..29: 13-bit friction override * 100.0 (0..81.91)
//       bits 30..31: 0 (exponent <= 0x7F -> never NaN/Inf)
//
// Bindings:
//   0: ColliderParams (uniform)
//   1: GpuColliderPrim[] (read)
//   2: grid_obs_sdf vec4<f32>[] (normal.xyz, signed distance .w)
//   3: grid_obs_vel vec4<f32>[] (surface velocity.xyz, packed wall material .w)

struct GpuColliderPrim {
  kind_flags: vec4<u32>,   // kind, flags (bit0=sticky, bit1=moving), pad, pad
  p0: vec4<f32>,           // center / plane normal / capsule A ; .w = radius
  p1: vec4<f32>,           // box half-extents / capsule B ; .w = plane offset or cylinder half-height
  vel_lin: vec4<f32>,      // vx, vy, vz ; .w = adhesion override (< 0 = domain default)
  vel_ang_adh: vec4<f32>,  // wx, wy, wz ; .w = friction override (< 0 = domain default)
  rotation: vec4<f32>,
  pivot: vec4<f32>,
  translation: vec4<f32>,
};

struct ColliderParams {
  grid_dims: vec4<u32>,     // nx, ny, nz, prim_count
  domain_min_dx: vec4<f32>, // min_x, min_y, min_z, dx
  flags: vec4<u32>,         // preserve_base_sdf, primitive offset, sweep distance bits, pad
};

@group(0) @binding(0) var<uniform> params: ColliderParams;
@group(0) @binding(1) var<storage, read> prims: array<GpuColliderPrim>;
@group(0) @binding(2) var<storage, read_write> grid_obs_sdf: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> grid_obs_vel: array<vec4<f32>>;

const SDF_FAR: f32 = 1e6;
const LEN_EPS: f32 = 1e-20;
const RADIUS_EPS: f32 = 1e-6;

fn safe_normalize(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
  let len2 = dot(v, v);
  if (len2 < 1e-20) {
    return fallback;
  }
  return v * inverseSqrt(len2);
}

fn pack_wall_material(prim: GpuColliderPrim) -> f32 {
  var bits: u32 = 1u; // bit 0: valid collider
  if ((prim.kind_flags.y & 1u) != 0u) {
    bits = bits | 2u; // bit 1: sticky
  }
  let adh = prim.vel_lin.w;
  if (adh >= 0.0 && adh <= 1e6) {
    bits = bits | 4u;
    let q = u32(clamp(round(adh * 20.0), 0.0, 8191.0));
    bits = bits | ((q & 8191u) << 4u);
  }
  let fric = prim.vel_ang_adh.w;
  if (fric >= 0.0 && fric <= 1e6) {
    bits = bits | 8u;
    let q = u32(clamp(round(fric * 100.0), 0.0, 8191.0));
    bits = bits | ((q & 8191u) << 17u);
  }
  return bitcast<f32>(bits);
}

fn sdf_plane(p: vec3<f32>, prim: GpuColliderPrim) -> vec4<f32> {
  let n = safe_normalize(prim.p0.xyz, vec3<f32>(0.0, 1.0, 0.0));
  let d = dot(p, n) - prim.p1.w;
  return vec4<f32>(n, d);
}

fn sdf_box(p: vec3<f32>, prim: GpuColliderPrim) -> vec4<f32> {
  let c = prim.p0.xyz;
  let h = max(prim.p1.xyz, vec3<f32>(RADIUS_EPS));
  let rel = p - c;
  let q = abs(rel) - h;

  let outside = max(q, vec3<f32>(0.0));
  let d_out = length(outside);
  let d_in = min(max(q.x, max(q.y, q.z)), 0.0);
  let d = d_out + d_in;

  var n: vec3<f32>;
  if (d_out > 1e-7) {
    let sg = vec3<f32>(
      select(-1.0, 1.0, rel.x >= 0.0),
      select(-1.0, 1.0, rel.y >= 0.0),
      select(-1.0, 1.0, rel.z >= 0.0),
    );
    n = safe_normalize(outside * sg, vec3<f32>(0.0, 1.0, 0.0));
  } else {
    if (q.x >= q.y && q.x >= q.z) {
      n = vec3<f32>(select(-1.0, 1.0, rel.x >= 0.0), 0.0, 0.0);
    } else if (q.y >= q.z) {
      n = vec3<f32>(0.0, select(-1.0, 1.0, rel.y >= 0.0), 0.0);
    } else {
      n = vec3<f32>(0.0, 0.0, select(-1.0, 1.0, rel.z >= 0.0));
    }
  }
  return vec4<f32>(n, d);
}

fn sdf_sphere(p: vec3<f32>, prim: GpuColliderPrim) -> vec4<f32> {
  let c = prim.p0.xyz;
  let r = max(prim.p0.w, RADIUS_EPS);
  let rel = p - c;
  let dist = length(rel);
  let n = safe_normalize(rel, vec3<f32>(0.0, 1.0, 0.0));
  return vec4<f32>(n, dist - r);
}

fn sdf_capsule(p: vec3<f32>, prim: GpuColliderPrim) -> vec4<f32> {
  let a = prim.p0.xyz;
  let b = prim.p1.xyz;
  let r = max(prim.p0.w, RADIUS_EPS);

  let ba = b - a;
  let pa = p - a;
  let ba_len2 = max(dot(ba, ba), LEN_EPS);
  let h = clamp(dot(pa, ba) / ba_len2, 0.0, 1.0);
  let closest = a + ba * h;
  let rel = p - closest;
  let dist = length(rel);
  let n = safe_normalize(rel, vec3<f32>(0.0, 1.0, 0.0));
  return vec4<f32>(n, dist - r);
}

fn sdf_cylinder(p: vec3<f32>, prim: GpuColliderPrim) -> vec4<f32> {
  let c = prim.p0.xyz;
  let r = max(prim.p0.w, RADIUS_EPS);
  let hh = max(prim.p1.w, RADIUS_EPS);
  let rel = p - c;

  let radial_len = length(rel.xy);
  let qx = radial_len - r;
  let qy = abs(rel.z) - hh;
  let q = vec2<f32>(qx, qy);
  let outside = max(q, vec2<f32>(0.0));
  let d = length(outside) + min(max(q.x, q.y), 0.0);

  let radial_dir2 = select(
    vec2<f32>(1.0, 0.0),
    rel.xy / max(radial_len, RADIUS_EPS),
    radial_len > RADIUS_EPS,
  );
  let axial_sign = select(-1.0, 1.0, rel.z >= 0.0);

  var n: vec3<f32>;
  if (q.x > 0.0 && q.y > 0.0) {
    let comb = vec3<f32>(radial_dir2.x * q.x, radial_dir2.y * q.x, axial_sign * q.y);
    n = safe_normalize(comb, vec3<f32>(0.0, 0.0, 1.0));
  } else if (q.x > q.y) {
    n = vec3<f32>(radial_dir2.x, radial_dir2.y, 0.0);
  } else {
    n = vec3<f32>(0.0, 0.0, axial_sign);
  }
  return vec4<f32>(n, d);
}

fn evaluate_prim(kind: u32, prim: GpuColliderPrim, p: vec3<f32>) -> vec4<f32> {
  switch (kind) {
    case 0u: {
      return sdf_plane(p, prim);
    }
    case 1u: {
      return sdf_box(p, prim);
    }
    case 2u: {
      return sdf_sphere(p, prim);
    }
    case 3u: {
      return sdf_capsule(p, prim);
    }
    case 4u: {
      return sdf_cylinder(p, prim);
    }
    default: {
      return vec4<f32>(0.0, 1.0, 0.0, SDF_FAR);
    }
  }
}

// All primitive data stays in bind space. The translation and quaternion
// are sampled at the end of this substep. Rewind by t seconds for continuous
// collision queries, using the *same* twist as the pressure boundary.
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
  return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

fn rigid_sdf(prim: GpuColliderPrim, p: vec3<f32>, t: f32) -> vec4<f32> {
  if (prim.kind_flags.z == 0u) { return evaluate_prim(prim.kind_flags.x, prim, p); }
  var q = prim.rotation;
  let omega = prim.vel_ang_adh.xyz;
  let spin = length(omega);
  if (t > 0.0 && spin > 1e-7) {
    let angle = -0.5 * spin * t;
    let a = omega * (sin(angle) / spin);
    let w = cos(angle);
    q = vec4<f32>(w * q.xyz + q.w * a + cross(a, q.xyz), w * q.w - dot(a, q.xyz));
  }
  let origin = prim.pivot.xyz + prim.translation.xyz - t * prim.vel_lin.xyz;
  let local = prim.pivot.xyz + rotate(vec4<f32>(-q.xyz, q.w), p - origin);
  let sd = evaluate_prim(prim.kind_flags.x, prim, local);
  return vec4<f32>(rotate(q, sd.xyz), sd.w);
}

fn surface_velocity(prim: GpuColliderPrim, p: vec3<f32>, t: f32) -> vec3<f32> {
  let rewind = select(0.0, t, prim.kind_flags.z != 0u);
  let origin = prim.pivot.xyz + prim.translation.xyz - rewind * prim.vel_lin.xyz;
  return prim.vel_lin.xyz + cross(prim.vel_ang_adh.xyz, p - origin);
}

@compute @workgroup_size(64)
fn voxelize_colliders(@builtin(global_invocation_id) gid: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  let prim_count = params.grid_dims.w;

  if (gid.x >= nx || gid.y >= ny || gid.z >= nz) {
    return;
  }
  let cell_idx = gid.x + gid.y * nx + gid.z * nx * ny;
  let cell_count = nx * ny * nz;
  if (cell_idx >= cell_count) {
    return;
  }

  let dx = params.domain_min_dx.w;
  let origin = params.domain_min_dx.xyz;
  let p = origin + (vec3<f32>(f32(gid.x), f32(gid.y), f32(gid.z)) + vec3<f32>(0.5)) * dx;

  let preserve = params.flags.x != 0u;

  var best_sdf: vec4<f32>;
  var best_vel: vec4<f32>;
  if (preserve) {
    best_sdf = grid_obs_sdf[cell_idx];
    best_vel = grid_obs_vel[cell_idx];
    if (!(best_sdf.w < SDF_FAR)) {
      best_sdf = vec4<f32>(0.0, 0.0, 1.0, SDF_FAR);
      best_vel = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
  } else {
    best_sdf = vec4<f32>(0.0, 0.0, 1.0, SDF_FAR);
    best_vel = vec4<f32>(0.0, 0.0, 0.0, 0.0);
  }

  let available = arrayLength(&prims) - params.flags.y;
  var count = prim_count;
  if (count > available) {
    count = available;
  }

  for (var i: u32 = 0u; i < count; i = i + 1u) {
    let prim = prims[params.flags.y + i];
    let kind = prim.kind_flags.x;

    let sd = rigid_sdf(prim, p, 0.0);
    let d = sd.w;
    var n = sd.xyz;

    if (!(abs(d) <= 1e30)) {
      continue;
    }

    let n_len2 = dot(n, n);
    if (n_len2 < 0.5) {
      if (kind == 1u) {
        n = vec3<f32>(0.0, 1.0, 0.0);
      } else if (kind == 4u) {
        n = vec3<f32>(0.0, 0.0, 1.0);
      } else {
        n = safe_normalize(p - prim.p0.xyz, vec3<f32>(0.0, 1.0, 0.0));
      }
    } else {
      n = n * inverseSqrt(n_len2);
    }

    if (d < best_sdf.w) {
      let v = surface_velocity(prim, p - n * d, 0.0);
      let mat_packed = pack_wall_material(prim);
      best_sdf = vec4<f32>(n, d);
      best_vel = vec4<f32>(v, mat_packed);
    }
  }

  grid_obs_sdf[cell_idx] = best_sdf;
  grid_obs_vel[cell_idx] = best_vel;
}

// Unified drift for primary liquid and secondary droplets. One dispatch
// after both velocity kicks: even a new spray record advances only once.
struct Sim {
  grid_dims: vec4<u32>,
  domain_min_dx: vec4<f32>,
  domain_max_inv_dx: vec4<f32>,
  gravity_dt: vec4<f32>,
  fluid_phys: vec4<f32>,
  rheology: vec4<f32>,
  adhesion_a: vec4<f32>,
  adhesion_b: vec4<f32>,
  whitewater_cfg: vec4<f32>,
  force_field: vec4<f32>,
  bounds_flags: vec4<u32>,
  extra: vec4<f32>,
  witness_min: vec4<f32>,
  witness_max: vec4<f32>,
};
struct Primary {
  pos_mass: vec4<f32>, vel_vol: vec4<f32>, c0_wet: vec4<f32>, c1_age: vec4<f32>, c2_flags: vec4<f32>,
};
struct Secondary {
  pos_life: vec4<f32>, vel_kind: vec4<f32>, extra_meta: vec4<f32>,
};
@group(0) @binding(4) var<uniform> sim: Sim;
@group(0) @binding(5) var<storage, read_write> particles: array<Primary>;
@group(0) @binding(6) var<storage, read_write> spray: array<Secondary>;
@group(0) @binding(7) var<storage, read_write> counts: array<atomic<u32>>;

fn cell_of(x: vec3<f32>) -> u32 {
  let g = (x - params.domain_min_dx.xyz) / params.domain_min_dx.w;
  let n = params.grid_dims.xyz;
  let c = vec3<u32>(clamp(floor(g), vec3<f32>(0.0), vec3<f32>(n) - vec3<f32>(1.0)));
  return c.x + n.x * (c.y + n.y * c.z);
}

struct Contact {
  time: f32, normal: vec3<f32>, wall: vec3<f32>, gap: f32, friction: f32,
};

// Conservative advancement. The closest tangent plane is a supporting
// plane of each convex primitive, so distance/closing_speed cannot skip a
// thin translating plate. For rotation bound additional approach by |w|r.
// Return the earliest hit in [0,remaining], not a frozen swept union.
fn first_hit(p: vec3<f32>, v: vec3<f32>, remaining: f32, skin: f32) -> Contact {
  var hit: Contact;
  hit.time = remaining + 1.0;
  let tol = 1e-4 * params.domain_min_dx.w;
  for (var i = 0u; i < params.grid_dims.w; i++) {
    let prim = prims[params.flags.y + i];
    let keyed = prim.kind_flags.z != 0u;
    let rel = select(v, v - prim.vel_lin.xyz, keyed);
    let spin = select(0.0, length(prim.vel_ang_adh.xyz), keyed);
    let r = length(p - prim.pivot.xyz - prim.translation.xyz) + remaining * (length(v) + length(prim.vel_lin.xyz));
    var time = 0.0;
    for (var it = 0; it < 24; it++) {
      let x = p + time * v;
      let sd = rigid_sdf(prim, x, remaining - time);
      let gap = sd.w - skin;
      let approach = -dot(rel, sd.xyz);
      if (gap <= tol) {
        let wall = surface_velocity(prim, x - sd.xyz * sd.w, remaining - time);
        if (time < hit.time && (gap < -tol || dot(v - wall, sd.xyz) < -1e-5 || approach > 1e-5)) {
          hit.time = time;
          hit.normal = sd.xyz;
          hit.wall = wall;
          hit.gap = gap;
          hit.friction = select(0.0, sim.adhesion_a.z, (prim.kind_flags.y & 1u) != 0u);
          if (prim.vel_ang_adh.w >= 0.0) { hit.friction = prim.vel_ang_adh.w; }
        }
        break;
      }
      let closing = approach + spin * r;
      if (closing <= 0.0) { break; }
      time += gap / closing;
      if (time > remaining || time >= hit.time) { break; }
    }
  }
  return hit;
}

// A caster/floor or jamb/door pinch can make alternating normals cancel.
// First retain the known side of contact if still feasible. Only in a
// genuinely closing gap search locally for a centre clearing the whole
// rigid union. This does not delete drops or change their age.
fn clear_centre(p: vec3<f32>, radius: f32) -> bool {
  let mask = sim.bounds_flags.x;
  for (var a = 0u; a < 3u; a++) {
    if ((mask & (1u << (2u * a))) != 0u && p[a] < sim.domain_min_dx[a] + radius) { return false; }
    if ((mask & (2u << (2u * a))) != 0u && p[a] > sim.domain_max_inv_dx[a] - radius) { return false; }
  }
  for (var i = 0u; i < params.grid_dims.w; i++) {
    if (rigid_sdf(prims[params.flags.y + i], p, 0.0).w < radius) { return false; }
  }
  return true;
}

fn resolve_pinch(p: vec3<f32>, start: vec3<f32>, radius: f32) -> vec3<f32> {
  if (clear_centre(p, radius)) { return p; }
  if (clear_centre(start, radius)) { return start; }
  let dx = params.domain_min_dx.w;
  var r = 0.0625 * dx;
  for (var ring = 0; ring < 6; ring++) {
    for (var k = 0u; k < 27u; k++) {
      if (k == 13u) { continue; }
      let d = vec3<f32>(f32(k % 3u), f32((k / 3u) % 3u), f32(k / 9u)) - vec3<f32>(1.0);
      let q = p + r * d;
      if (clear_centre(q, radius)) { return q; }
    }
    r *= 2.0;
  }
  return p;
}

struct Drift {
  pos: vec3<f32>,
  vel: vec3<f32>,
  live: bool,
};

fn drift(start: vec3<f32>, velocity: vec3<f32>, radius: f32, secondary: bool) -> Drift {
  let dt = sim.gravity_dt.w;
  let dx = params.domain_min_dx.w;
  let restitution = select(0.0, 0.28, secondary);
  var left = dt;
  var p = start;
  var v = velocity;
  // A centre sample differs by <= sqrt(3)/2 dx from the analytic
  // distance. Add both displacements to reject only unreachable solids.
  let reach = length(v) * dt + bitcast<f32>(params.flags.z) + radius + dx;
  if (params.grid_dims.w > 0u && grid_obs_sdf[cell_of(p)].w <= reach) {
    for (var bounce = 0; bounce < 4; bounce++) {
      let hit = first_hit(p, v, left, radius);
      if (hit.time > left) { break; }
      p += hit.time * v + hit.normal * (0.0002 * dx - hit.gap);
      left -= hit.time;
      let rel = v - hit.wall;
      let vn = dot(rel, hit.normal);
      let vt = rel - hit.normal * vn;
      let slide = exp(-8.0 * hit.friction * dt);
      v -= hit.normal * ((1.0 + restitution) * min(vn, 0.0)) + vt * (1.0 - slide);
      if (bounce == 3) { left = 0.0; }
    }
  }

  // Existing CPU triangle bands are static and may share the domain with
  // moving analytic primitives. Reconstruct local distance from their
  // pseudonormals and advance in at most half-voxel segments.
  if (params.flags.x != 0u) {
    let steps = clamp(u32(ceil(length(v) * left / (0.5 * dx))), 1u, 64u);
    for (var j = 0u; j < steps; j++) {
      p += v * (left / f32(steps));
      let index = cell_of(p);
      let a = grid_obs_sdf[index];
      if (a.w > dx + radius) { continue; }
      let n = safe_normalize(a.xyz, vec3<f32>(0.0, 0.0, 1.0));
      let pc = params.domain_min_dx.xyz + (floor((p - params.domain_min_dx.xyz) / dx) + vec3<f32>(0.5)) * dx;
      let gap = a.w + dot(p - pc, n) - radius;
      if (gap < 0.0) {
        p -= n * gap;
        v -= n * ((1.0 + restitution) * min(dot(v - grid_obs_vel[index].xyz, n), 0.0));
      }
    }
  } else {
    p += v * left;
  }

  let margin = select(dx, radius, secondary);
  let lo = sim.domain_min_dx.xyz;
  let hi = sim.domain_max_inv_dx.xyz;
  let mask = sim.bounds_flags.x;
  var live = true;
  for (var axis = 0u; axis < 3u; axis++) {
    if ((mask & (1u << (2u * axis))) != 0u) {
      if (p[axis] < lo[axis] + margin) {
        p[axis] = lo[axis] + margin;
        v[axis] -= (1.0 + restitution) * min(v[axis], 0.0);
      }
    } else if (p[axis] < lo[axis]) { live = false; }
    if ((mask & (2u << (2u * axis))) != 0u) {
      if (p[axis] > hi[axis] - margin) {
        p[axis] = hi[axis] - margin;
        v[axis] -= (1.0 + restitution) * max(v[axis], 0.0);
      }
    } else if (p[axis] > hi[axis]) { live = false; }
  }

  // Recheck seams at the actual end pose. A projection from one wall can
  // put a point inside its neighbour (jamb/leaf or leaf/lintel).
  if (params.grid_dims.w > 0u && grid_obs_sdf[cell_of(p)].w <= radius + 1.5 * dx) {
    for (var iter = 0u; iter < 4u; iter++) {
      var corrected = false;
      for (var i = 0u; i < params.grid_dims.w; i++) {
        let prim = prims[params.flags.y + i];
        let sd = rigid_sdf(prim, p, 0.0);
        if (params.flags.w > 0u && iter == 0u && sd.w < radius + select(0.42 * dx, 0.04 * dx, secondary)) {
          deposit(i, prim, p - sd.w * sd.xyz, sd.xyz, secondary);
        }
        if (sd.w < radius) {
          let wall = surface_velocity(prim, p - sd.xyz * sd.w, 0.0);
          p += sd.xyz * (radius - sd.w + 0.0001 * dx);
          v -= sd.xyz * ((1.0 + restitution) * min(dot(v - wall, sd.xyz), 0.0));
          corrected = true;
        }
      }
      if (!corrected) { break; }
      if (iter == 3u) { p = resolve_pinch(p, start, radius); }
    }
  }
  let speed = length(v);
  if (speed > sim.rheology.w) {
    if (!secondary) { atomicAdd(&counts[4], 1u); }
    v *= sim.rheology.w / speed;
  }
  return Drift(p, v, live);
}

// Count violations in the existing summary readback, including
// between output samples. No host readback of primary particle arrays.
fn witness(p: vec3<f32>, lane: u32) {
  if (sim.witness_min.w > 0.0 && all(p >= sim.witness_min.xyz) && all(p <= sim.witness_max.xyz)) {
    atomicAdd(&counts[lane], 1u);
  }
}

@compute @workgroup_size(128)
fn advect_particles(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  let last = (sim.bounds_flags.y & 65536u) != 0u;
  if (i < sim.grid_dims.w) {
    let p = particles[i];
    let flags = bitcast<u32>(p.c2_flags.w);
    if ((flags & 1u) != 0u) {
      let state = drift(p.pos_mass.xyz, p.vel_vol.xyz, params.domain_min_dx.w * 0.15, false);
      particles[i].pos_mass = vec4<f32>(state.pos, p.pos_mass.w);
      particles[i].vel_vol = vec4<f32>(state.vel, p.vel_vol.w);
      particles[i].c2_flags.w = bitcast<f32>(select(0u, flags & ~4u, state.live));
      witness(state.pos, 1u);
      atomicMax(&counts[6], u32(length(state.vel) * 4096.0));
    }
  }
  if (i < u32(sim.whitewater_cfg.w)) {
    let w = spray[i];
    if (w.pos_life.w > 0.0) {
      let state = drift(w.pos_life.xyz, w.vel_kind.xyz, w.extra_meta.x, true);
      spray[i].pos_life = vec4<f32>(state.pos, select(0.0, w.pos_life.w, state.live));
      spray[i].vel_kind = vec4<f32>(state.vel, w.vel_kind.w);
      witness(state.pos, 2u);
      if (last && state.live) { atomicAdd(&counts[3], 1u); }
    }
  }
}

// Optional box-face atlas. Contacts are accumulated throughout the step
// in the rigid owner's rest coordinates, never in world / screen pixels.
struct WetChart {
  span: vec4<u32>, // primitive, first texel, width, height
  origin: vec4<f32>,
  u: vec4<f32>,    // unit vector and reciprocal pitch
  v: vec4<f32>,
  flow: vec4<f32>, // tangential gravity, frame dt, dx
}
@group(0) @binding(8) var<storage, read> charts: array<WetChart>;
@group(0) @binding(9) var<storage, read_write> hits: array<atomic<u32>>;
@group(0) @binding(10) var<storage, read> previous_film: array<vec4<f32>>;
@group(0) @binding(11) var<storage, read_write> next_film: array<vec4<f32>>;

fn deposit(i: u32, prim: GpuColliderPrim, point: vec3<f32>, normal: vec3<f32>, secondary: bool) {
  for (var k = 0u; k < params.flags.w; k++) {
    let c = charts[k];
    if (c.span.x != i) { continue; }
    let n = rotate(prim.rotation, cross(c.u.xyz, c.v.xyz));
    if (dot(n, normal) < 0.70) { continue; }
    let local = prim.pivot.xyz + rotate(vec4<f32>(-prim.rotation.xyz, prim.rotation.w),
                                    point - prim.pivot.xyz - prim.translation.xyz) - c.origin.xyz;
    let uv = vec2<f32>(dot(local, c.u.xyz) * c.u.w, dot(local, c.v.xyz) * c.v.w);
    if (any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(c.span.zw))) { continue; }
    // Subtexel contact footprint. A hit between four texels must not
    // turn into a stair-stepped square or a chain of disconnected dots.
    let centre = uv - vec2<f32>(0.5);
    let base = vec2<i32>(floor(centre));
    for (var y = 0; y < 2; y++) {
      for (var x = 0; x < 2; x++) {
        let q = base + vec2<i32>(x, y);
        if (any(q < vec2<i32>(0)) || any(q >= vec2<i32>(c.span.zw))) { continue; }
        let t = vec2<f32>(q) - centre;
        let falloff = 1.0 - smoothstep(0.1, 1.3, dot(t, t));
        let weight = u32(round(falloff * select(255.0, 88.0, secondary)));
        atomicMax(&hits[c.span.y + u32(q.x) + u32(q.y) * c.span.z], weight);
      }
    }
  }
}

// Thin viscous runoff v = rho h² g_t/(3 mu), positive upwind flux
// (sum Courant numbers <= 0.9). Hold an independent, slowly drying
// stain at the contact site; an uncovered wall never goes dry instantly.
fn runoff(c: WetChart, h: f32) -> vec2<f32> {
  let v = c.flow.xy * (1060.0 / (3.0 * 0.045)) * h * h;
  let courant = abs(v) * c.flow.z * vec2<f32>(c.u.w, c.v.w);
  return v * min(1.0, 0.90 / max(courant.x + courant.y, 1e-6));
}

@compute @workgroup_size(8, 8, 1)
fn advance_wetting(@builtin(global_invocation_id) gid: vec3<u32>) {
  let c = charts[gid.z];
  if (any(gid.xy >= c.span.zw)) { return; }
  let i = c.span.y + gid.x + gid.y * c.span.z;
  let dt = c.flow.z;
  let old = previous_film[i];
  let speed = runoff(c, old.x);
  let dx = vec2<f32>(c.u.w, c.v.w);
  var h = old.x * (1.0 - dot(abs(speed) * dt, dx));
  for (var axis = 0u; axis < 2u; axis++) {
    let diff = select(-1, 1, c.flow[axis] < 0.0);
    let q = i32(gid[axis]) + diff;
    if (q < 0 || q >= i32(c.span[axis + 2u])) { continue; }
    let j = u32(i32(i) + diff * select(1, i32(c.span.z), axis == 1u));
    let src = previous_film[j].x;
    h += src * abs(runoff(c, src)[axis]) * dt * dx[axis];
  }
  let contact = f32(atomicExchange(&hits[i], 0u)) / 255.0;
  var key = i * 747796405u + 2891336453u;
  key = ((key >> ((key >> 28u) + 4u)) ^ key) * 277803737u;
  let pin = f32((key ^ (key >> 22u)) >> 24u) / 255.0;
  h = max(h * exp(-dt * 0.35), contact * (0.0007 + 0.0011 * pin));
  h = min(h, 0.0025);
  let wet = max(old.w * exp(-0.08 * dt), max(contact, smoothstep(0.00005, 0.0008, h)));
  next_film[i] = vec4<f32>(h, h * runoff(c, h), wet);
}
