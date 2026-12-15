// =============================================================================
// liquid_g2p.wgsl (V3 — Centred Staggered MAC APIC/FLIP Gather, Substep-Invariant
// Time-Rate Wall Adhesion, Per-Collider Sticky ABI, Distinct Stuck Count)
//
// Standalone portable WGSL 1.0 compute shader (Vulkan / Metal / DX12).
// =============================================================================

struct GpuParticle {
  pos_mass: vec4<f32>,
  vel_vol:  vec4<f32>,
  c0_wet:   vec4<f32>,
  c1_age:   vec4<f32>,
  c2_flags: vec4<f32>,
};

struct GpuSimParams {
  grid_dims:         vec4<u32>,   // nx, ny, nz, particle_count
  domain_min_dx:     vec4<f32>,   // min_x, min_y, min_z, dx
  domain_max_inv_dx: vec4<f32>,   // max_x, max_y, max_z, inv_dx
  gravity_dt:        vec4<f32>,   // gx, gy, gz, dt
  fluid_phys:        vec4<f32>,   // rest_density, bulk_modulus, viscosity, surface_tension
  rheology:          vec4<f32>,   // shear_thinning_n, yield_stress, flip_ratio, max_speed
  adhesion_a:        vec4<f32>,   // adhesion_strength, contact_angle_cos, wall_friction, detach_velocity
  adhesion_b:        vec4<f32>,   // rivulet_aniso, band_voxels, pin_noise, kinetic_friction_ratio
  whitewater_cfg:    vec4<f32>,   // emit_vel_thresh, emit_crest_thresh, air_drag, max_whitewater_f32
  force_field:       vec4<f32>,   // wind_x, wind_y, wind_z, vortex_strength
  bounds_flags:      vec4<u32>,   // boundary_mask, substep_index | (is_last<<16), frame_index, max_particles
  extra:             vec4<f32>,   // time_s, spray_radius_min_m, adhesion_yield_stress, secondary_lifetime_s
  witness_min: vec4<f32>,
  witness_max: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: GpuSimParams;
@group(0) @binding(1) var<storage, read_write> particles: array<GpuParticle>;
@group(0) @binding(2) var<storage, read> grid_vel: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> grid_vel_prev: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> grid_obs_sdf: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read> grid_obs_vel: array<vec4<f32>>;
@group(0) @binding(7) var<storage, read_write> counters: array<atomic<u32>>;

fn finite_f32(x: f32) -> bool {
  return (x == x) && (abs(x) < 3.0e38);
}

fn finite_v3(v: vec3<f32>) -> bool {
  return finite_f32(v.x) && finite_f32(v.y) && finite_f32(v.z);
}

fn finite_v4(v: vec4<f32>) -> bool {
  return finite_f32(v.x) && finite_f32(v.y) && finite_f32(v.z) && finite_f32(v.w);
}

fn grid_inv_dx() -> f32 {
  let dx = max(params.domain_min_dx.w, 1.0e-9);
  let stored = params.domain_max_inv_dx.w;
  return select(1.0 / dx, stored, stored > 0.0);
}

fn world_to_grid(pos: vec3<f32>) -> vec3<f32> {
  return (pos - params.domain_min_dx.xyz) * grid_inv_dx();
}

fn cell_index_clamped(x: i32, y: i32, z: i32) -> u32 {
  let nx = max(i32(params.grid_dims.x), 1);
  let ny = max(i32(params.grid_dims.y), 1);
  let nz = max(i32(params.grid_dims.z), 1);
  let cx = u32(clamp(x, 0, nx - 1));
  let cy = u32(clamp(y, 0, ny - 1));
  let cz = u32(clamp(z, 0, nz - 1));
  return cx + cy * u32(nx) + cz * u32(nx) * u32(ny);
}

fn face_index_clamped(x: i32, y: i32, z: i32) -> u32 {
  let fx = max(i32(params.grid_dims.x) + 1, 2);
  let fy = max(i32(params.grid_dims.y) + 1, 2);
  let fz = max(i32(params.grid_dims.z) + 1, 2);
  let cx = u32(clamp(x, 0, fx - 1));
  let cy = u32(clamp(y, 0, fy - 1));
  let cz = u32(clamp(z, 0, fz - 1));
  return cx + cy * u32(fx) + cz * u32(fx) * u32(fy);
}

fn bspline_weights(t: f32) -> vec3<f32> {
  // Do not move particles half a voxel inward when a domain clips
  // support. Both transfers renormalize the surviving face weights.
  let d = abs(vec3<f32>(0.0, 1.0, 2.0) - vec3<f32>(t));
  let tail = max(vec3<f32>(1.5) - d, vec3<f32>(0.0));
  return select(0.5 * tail * tail, vec3<f32>(0.75) - d * d, d < vec3<f32>(0.5));
}

fn hash_u32(v: u32) -> u32 {
  var x = v;
  x = x ^ (x >> 16u);
  x = x * 2146121005u;
  x = x ^ (x >> 15u);
  x = x * 2221713035u;
  x = x ^ (x >> 16u);
  return x;
}

struct WallMat {
  sticky: bool,
  adhesion: f32,
  friction: f32,
};

fn decode_wall_mat(packed_f: f32, dom_adh: f32, dom_fric: f32) -> WallMat {
  let bits = bitcast<u32>(packed_f);
  let has_wall = (bits & 1u) != 0u;
  var wm: WallMat;
  if (!has_wall) {
    wm.sticky = dom_adh > 0.0;
    wm.adhesion = dom_adh;
    wm.friction = dom_fric;
    return wm;
  }
  let sticky = (bits & 2u) != 0u;
  let has_adh = (bits & 4u) != 0u;
  let has_fric = (bits & 8u) != 0u;
  let adh_q = f32((bits >> 4u) & 8191u) * 0.05;
  let fric_q = f32((bits >> 17u) & 8191u) * 0.01;

  wm.sticky = sticky || (has_adh && adh_q > 0.0);
  if (has_adh) {
    wm.adhesion = adh_q;
  } else if (sticky) {
    wm.adhesion = dom_adh;
  } else {
    wm.adhesion = 0.0;
  }
  wm.friction = select(dom_fric, fric_q, has_fric);
  return wm;
}

fn sample_sdf_gp(gp_in: vec3<f32>) -> f32 {
  var gp = select(vec3<f32>(0.0), gp_in, finite_v3(gp_in));
  gp = clamp(gp, vec3<f32>(-1.0e6), vec3<f32>(1.0e6));
  let f = floor(gp);
  let t = clamp(gp - f, vec3<f32>(0.0), vec3<f32>(1.0));
  let b = vec3<i32>(f);

  let c000 = grid_obs_sdf[cell_index_clamped(b.x,     b.y,     b.z)].w;
  let c100 = grid_obs_sdf[cell_index_clamped(b.x + 1, b.y,     b.z)].w;
  let c010 = grid_obs_sdf[cell_index_clamped(b.x,     b.y + 1, b.z)].w;
  let c110 = grid_obs_sdf[cell_index_clamped(b.x + 1, b.y + 1, b.z)].w;
  let c001 = grid_obs_sdf[cell_index_clamped(b.x,     b.y,     b.z + 1)].w;
  let c101 = grid_obs_sdf[cell_index_clamped(b.x + 1, b.y,     b.z + 1)].w;
  let c011 = grid_obs_sdf[cell_index_clamped(b.x,     b.y + 1, b.z + 1)].w;
  let c111 = grid_obs_sdf[cell_index_clamped(b.x + 1, b.y + 1, b.z + 1)].w;

  let c00 = mix(c000, c100, t.x);
  let c10 = mix(c010, c110, t.x);
  let c01 = mix(c001, c101, t.x);
  let c11 = mix(c011, c111, t.x);
  return mix(mix(c00, c10, t.y), mix(c01, c11, t.y), t.z);
}

fn sample_sdf_world(pos: vec3<f32>) -> f32 {
  return sample_sdf_gp(world_to_grid(pos) - vec3<f32>(0.5));
}

fn sample_obsvel_world(pos: vec3<f32>) -> vec3<f32> {
  var gp = world_to_grid(pos) - vec3<f32>(0.5);
  gp = select(vec3<f32>(0.0), gp, finite_v3(gp));
  gp = clamp(gp, vec3<f32>(-1.0e6), vec3<f32>(1.0e6));
  let f = floor(gp);
  let t = clamp(gp - f, vec3<f32>(0.0), vec3<f32>(1.0));
  let b = vec3<i32>(f);

  let c000 = grid_obs_vel[cell_index_clamped(b.x,     b.y,     b.z)].xyz;
  let c100 = grid_obs_vel[cell_index_clamped(b.x + 1, b.y,     b.z)].xyz;
  let c010 = grid_obs_vel[cell_index_clamped(b.x,     b.y + 1, b.z)].xyz;
  let c110 = grid_obs_vel[cell_index_clamped(b.x + 1, b.y + 1, b.z)].xyz;
  let c001 = grid_obs_vel[cell_index_clamped(b.x,     b.y,     b.z + 1)].xyz;
  let c101 = grid_obs_vel[cell_index_clamped(b.x + 1, b.y,     b.z + 1)].xyz;
  let c011 = grid_obs_vel[cell_index_clamped(b.x,     b.y + 1, b.z + 1)].xyz;
  let c111 = grid_obs_vel[cell_index_clamped(b.x + 1, b.y + 1, b.z + 1)].xyz;

  let c00 = mix(c000, c100, t.x);
  let c10 = mix(c010, c110, t.x);
  let c01 = mix(c001, c101, t.x);
  let c11 = mix(c011, c111, t.x);
  return mix(mix(c00, c10, t.y), mix(c01, c11, t.y), t.z);
}

// Nearest-cell fetch for packed wall-material bits (never interpolated!).
fn sample_wall_mat_world(pos: vec3<f32>, dom_adh: f32, dom_fric: f32) -> WallMat {
  let gp = world_to_grid(pos);
  let ci = cell_index_clamped(i32(floor(gp.x)), i32(floor(gp.y)), i32(floor(gp.z)));
  return decode_wall_mat(grid_obs_vel[ci].w, dom_adh, dom_fric);
}

fn sdf_normal_world(pos: vec3<f32>) -> vec3<f32> {
  let e = max(params.domain_min_dx.w, 1.0e-6);
  let gx = sample_sdf_world(pos + vec3<f32>(e, 0.0, 0.0)) - sample_sdf_world(pos - vec3<f32>(e, 0.0, 0.0));
  let gy = sample_sdf_world(pos + vec3<f32>(0.0, e, 0.0)) - sample_sdf_world(pos - vec3<f32>(0.0, e, 0.0));
  let gz = sample_sdf_world(pos + vec3<f32>(0.0, 0.0, e)) - sample_sdf_world(pos - vec3<f32>(0.0, 0.0, e));
  let g = vec3<f32>(gx, gy, gz);
  let gl = length(g);
  return select(vec3<f32>(0.0, 1.0, 0.0), g / max(gl, 1.0e-9), gl > 1.0e-9);
}

fn liquid_mass(c: vec3<i32>) -> f32 {
  if (any(c < vec3<i32>(0)) || any(c >= vec3<i32>(params.grid_dims.xyz))) { return 1.0; }
  if (grid_obs_sdf[cell_index_clamped(c.x, c.y, c.z)].w <= 0.0) { return 1.0; }
  return grid_vel[face_index_clamped(c.x, c.y, c.z)].w;
}

struct Fit {
  pic: f32,
  prev: f32,
  row: vec3<f32>,
};

// Weighted affine least squares in voxel units. At a slip wall E[r] is
// nonzero: the raw moment E[ur] would turn constant tangential motion into
// shear. Fit the slope to Cov(u,r), retaining E[u] as the intercept at E[r].
fn gather_face(axis: u32, base: vec3<i32>, frac: vec3<f32>, old: f32, inv_dx: f32) -> Fit {
  let wx = bspline_weights(frac.x);
  let wy = bspline_weights(frac.y);
  let wz = bspline_weights(frac.z);
  var weight = 0.0;
  var first = vec3<f32>(0.0);
  var diag = vec3<f32>(0.0);
  var off = vec3<f32>(0.0);
  var ur = vec3<f32>(0.0);
  var u = 0.0;
  var prev = 0.0;
  for (var k = 0u; k < 27u; k++) {
    let o = vec3<u32>(k % 3u, (k / 3u) % 3u, k / 9u);
    let w = wx[o.x] * wy[o.y] * wz[o.z];
    if (w < 1e-9) { continue; }
    let f = base + vec3<i32>(o);
    let fi = face_index_clamped(f.x, f.y, f.z);
    let snap = grid_vel_prev[fi];
    if ((bitcast<u32>(snap.w) & (1u << axis)) == 0u) { continue; }
    let v = grid_vel[fi][axis];
    if (!finite_f32(v) || !finite_f32(snap[axis])) { continue; }
    let r = vec3<f32>(o) - frac;
    weight += w;
    first += w * r;
    diag += w * r * r;
    off += w * r.yzx * r.zxy;
    u += w * v;
    prev += w * snap[axis];
    ur += (w * v) * r;
  }
  if (weight < 1e-5) { return Fit(old, old, vec3<f32>(0.0)); }
  let mean = first / weight;
  let cov = (ur - u * mean) / weight;
  var row = cov * 4.0;
  if (weight < 0.99999) {
    // Symmetric covariance, off = (yz,zx,xy). Tikhonov floor for
    // corners with a missing dimension; never invert a tiny determinant.
    let a = max(diag / weight - mean * mean, vec3<f32>(0.0)) + vec3<f32>(0.001);
    let b = off / weight - mean.yzx * mean.zxy;
    let x = vec3<f32>(a.x, b.z, b.y);
    let y = vec3<f32>(b.z, a.y, b.x);
    let z = vec3<f32>(b.y, b.x, a.z);
    let adj = mat3x3<f32>(cross(y, z), cross(z, x), cross(x, y));
    let det = dot(x, adj[0]);
    if (det > 1e-6 && weight > 0.05) {
      row = (adj * cov) / det;
    } else {
      row = vec3<f32>(0.0);
    }
  }
  return Fit(u / weight, prev / weight, row * inv_dx);
}

@compute @workgroup_size(128)
fn g2p_advect(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
  let pid = gid.x + gid.y * ng.x * 128u;
  let nx = i32(params.grid_dims.x);
  let ny = i32(params.grid_dims.y);
  let nz = i32(params.grid_dims.z);
  if (nx < 2 || ny < 2 || nz < 2) {
    return;
  }

  let particle_count = min(params.grid_dims.w, u32(arrayLength(&particles)));
  if (pid >= particle_count) {
    return;
  }

  var p = particles[pid];
  let flags_in = bitcast<u32>(p.c2_flags.w);
  if ((flags_in & 1u) == 0u) {
    return;
  }
  var flags = flags_in;

  let dx = max(params.domain_min_dx.w, 1.0e-9);
  let inv_dx = grid_inv_dx();
  let dt = max(params.gravity_dt.w, 0.0);
  let domain_min = params.domain_min_dx.xyz;
  let domain_max = params.domain_max_inv_dx.xyz;

  var pos = select(0.5 * (domain_min + domain_max), p.pos_mass.xyz, finite_v3(p.pos_mass.xyz));
  var vel = select(vec3<f32>(0.0), p.vel_vol.xyz, finite_v3(p.vel_vol.xyz));

  // ---- Adjoint Staggered MAC 3x3x3 B-spline Gather ----
  let rel = world_to_grid(pos);

  let dims_c = vec3<f32>(f32(nx), f32(ny), f32(nz));
  let gp_c = rel - vec3<f32>(0.5);
  let max_base_c = max(dims_c - vec3<f32>(3.0), vec3<f32>(0.0));
  let base_cf = clamp(floor(gp_c - vec3<f32>(0.5)), vec3<f32>(0.0), max_base_c);
  let base_c = vec3<i32>(base_cf);
  let frac_c = gp_c - base_cf;
  let dims_f = vec3<f32>(f32(nx + 1), f32(ny + 1), f32(nz + 1));
  let gp_f = clamp(rel, vec3<f32>(0.0), dims_f - vec3<f32>(1.0));
  let max_base_f = max(dims_f - vec3<f32>(3.0), vec3<f32>(0.0));
  let base_ff = clamp(floor(gp_f - vec3<f32>(0.5)), vec3<f32>(0.0), max_base_f);
  let base_f = vec3<i32>(base_ff);
  let frac_f = gp_f - base_ff;
  let u = gather_face(0u, vec3<i32>(base_f.x, base_c.y, base_c.z), vec3<f32>(frac_f.x, frac_c.y, frac_c.z), vel.x, inv_dx);
  let v = gather_face(1u, vec3<i32>(base_c.x, base_f.y, base_c.z), vec3<f32>(frac_c.x, frac_f.y, frac_c.z), vel.y, inv_dx);
  let w = gather_face(2u, vec3<i32>(base_c.x, base_c.y, base_f.z), vec3<f32>(frac_c.x, frac_c.y, frac_f.z), vel.z, inv_dx);
  let v_pic = vec3<f32>(u.pic, v.pic, w.pic);
  let v_prev = vec3<f32>(u.prev, v.prev, w.prev);
  let c_row0 = u.row;
  let c_row1 = v.row;
  let c_row2 = w.row;

  // ---- APIC / FLIP Blend ----
  let flip = clamp(params.rheology.z, 0.0, 1.0);
  let v_flip = vel + (v_pic - v_prev);
  var v_new = mix(v_pic, v_flip, flip);
  if (!finite_v3(v_new)) {
    v_new = vec3<f32>(0.0);
  }

  let max_speed = max(params.rheology.w, 0.0);
  if (max_speed > 1.0e-6) {
    let spd = length(v_new);
    if (spd > max_speed) {
      atomicAdd(&counters[4], 1u);
      v_new *= max_speed / spd;
    }
  }

  // At a closed domain face the pressure kick has already removed part of
  // the incoming normal momentum. Account for that impulse (not the speed
  // along a slip wall) in the Coulomb friction budget at impact.
  let end_mask = params.bounds_flags.x;
  let contact_band = 1.75 * dx;
  let mu = params.adhesion_a.z * params.adhesion_b.w;
  for (var a = 0u; a < 3u; a++) {
    let upper = domain_max[a] - pos[a] < pos[a] - domain_min[a];
    let bit = select(1u, 2u, upper) << (2u * a);
    let d = select(pos[a] - domain_min[a], domain_max[a] - pos[a], upper);
    if (d < contact_band && (end_mask & bit) != 0u) {
      let n = vec3<f32>(vec3<u32>(0u, 1u, 2u) == vec3<u32>(a)) * select(1.0, -1.0, upper);
      let vn = dot(v_new, n);
      let impulse = max(min(vn, 0.0) - dot(vel, n), 0.0);
      let rel_t = v_new - vn * n;
      let coverage = clamp((contact_band - d) / (0.75 * dx), 0.0, 1.0);
      // Unresolved rough-wall shear stress scales as rho C_f |u|u.
      // Integrate the quadratic term implicitly across the contact band;
      // no wall work in the bulk or when friction is zero.
      let sliding = max(0.0, 1.0 - coverage * mu * impulse / max(length(rel_t), 1e-6));
      let drag = coverage * 0.20 * mu * length(rel_t) * dt * inv_dx;
      v_new -= rel_t * (1.0 - sliding / (1.0 + drag));
    }
  }

  // ---- Substep-Invariant Time-Rate Wall Adhesion & Per-Collider Sticky ABI ----
  let sdf_now = sample_sdf_world(pos);
  let obs_vel_now = sample_obsvel_world(pos);
  let dom_adh = max(params.adhesion_a.x, 0.0);
  let dom_fric = clamp(params.adhesion_a.z, 0.0, 100.0);
  let wm = sample_wall_mat_world(pos, dom_adh, dom_fric);

  var wetness = clamp(p.c0_wet.w, 0.0, 1.0);
  let detach_vel = max(params.adhesion_a.w, 0.0);
  let adhesion_band = max(params.adhesion_b.y, 0.0) * dx;
  var stuck = false;

  if (wm.sticky && wm.adhesion > 1.0e-6 && adhesion_band > 1.0e-9 && sdf_now < adhesion_band) {
    let band_t = clamp(1.0 - max(sdf_now, 0.0) / adhesion_band, 0.0, 1.0);
    let n_wall = sdf_normal_world(pos);
    let v_rel = v_new - obs_vel_now;
    let vn = dot(v_rel, n_wall);
    let vt = v_rel - n_wall * vn;

    // Continuous time-rate viscous wall drag: exp(-k * dt) -> invariant to substep count!
    let k_drag = (1.5 + 4.0 * wm.friction) * min(wm.adhesion * 0.12, 6.0) * band_t;
    let drag_factor = exp(-k_drag * dt);
    v_new = v_new - vt * (1.0 - drag_factor);

    // Normal grip below detach_vel (time-rate exponential)
    let k_norm = min(wm.adhesion * 0.5, 25.0) * band_t;
    let norm_hold = 1.0 - exp(-k_norm * dt);
    if (vn < 0.0) {
      v_new = v_new - n_wall * vn * norm_hold;
    } else if (detach_vel > 1.0e-5 && vn < detach_vel) {
      let hold = norm_hold * exp(-vn / detach_vel);
      v_new = v_new - n_wall * vn * hold;
    }

    // Time-rate wetting accumulation
    wetness = clamp(wetness + (4.0 * band_t) * dt, 0.0, 1.0);

    if (length(v_new - obs_vel_now) < detach_vel) {
      let stick_hold = 1.0 - exp(-min(wm.adhesion * 0.6, 30.0) * band_t * dt);
      v_new = mix(v_new, obs_vel_now, stick_hold);
      stuck = true;
    }
  } else {
    wetness = clamp(wetness * exp(-0.8 * dt), 0.0, 1.0);
  }

  // Count distinct stuck particles on the final substep of the frame (bit 16 of bounds_flags.y)
  let is_last_substep = (params.bounds_flags.y & 65536u) != 0u;
  if (stuck && is_last_substep) {
    atomicAdd(&counters[7], 1u);
  }

  // Mark birth candidates on actual liquid/air support. A moving solid
  // nearby is neither necessary nor sufficient, nor is a uniform boost.
  // The per-second rate is independent of how many CFL steps were needed.
  // A particle-local fixed-point phase follows Morton reordering.
  var phase = select(flags >> 3u, hash_u32(pid + params.bounds_flags.z * 2891336453u) & 65535u, p.c1_age.w == 0.0);
  flags &= 3u;
  if (params.whitewater_cfg.w > 0.0 && length(v_new) > params.whitewater_cfg.x) {
    let c = vec3<i32>(floor(rel));
    let mass = liquid_mass(c);
    let air = min(min(liquid_mass(c + vec3<i32>(1, 0, 0)), liquid_mass(c - vec3<i32>(1, 0, 0))),
                  min(min(liquid_mass(c + vec3<i32>(0, 1, 0)), liquid_mass(c - vec3<i32>(0, 1, 0))),
                      min(liquid_mass(c + vec3<i32>(0, 0, 1)), liquid_mass(c - vec3<i32>(0, 0, 1)))));
    let strain = 0.25 * dx * sqrt(dot(c_row0, c_row0) + dot(c_row1, c_row1) + dot(c_row2, c_row2));
    let kick = length(v_pic - v_prev - (params.gravity_dt.xyz + params.force_field.xyz) * dt);
    let crest = max(strain, kick);
    let threshold = max(params.whitewater_cfg.y, 0.001);
    let weber = params.fluid_phys.x * crest * crest * dx / max(1e-6, params.fluid_phys.w);
    if (air < 0.24 && mass < 0.98 && crest > threshold && weber > 12.0) {
      let rate = min(12.0, 3.0 * (crest / threshold - 1.0));
      phase += u32(round(rate * dt * 65536.0));
      if (phase >= 65536u) {
        flags |= 4u;
      }
    }
  }
  flags |= (phase & 65535u) << 3u;
  flags = select(flags & ~2u, flags | 2u, stuck);

  let c_lim = vec3<f32>(200.0);
  p.pos_mass = vec4<f32>(pos, p.pos_mass.w);
  p.vel_vol = vec4<f32>(v_new, p.vel_vol.w);
  p.c0_wet = vec4<f32>(clamp(c_row0, -c_lim, c_lim), clamp(wetness, 0.0, 1.0));
  p.c1_age = vec4<f32>(clamp(c_row1, -c_lim, c_lim), max(p.c1_age.w, 0.0) + dt);
  p.c2_flags = vec4<f32>(clamp(c_row2, -c_lim, c_lim), bitcast<f32>(flags));
  particles[pid] = p;
}
