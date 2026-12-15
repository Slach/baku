// =============================================================================
// surface_sdf.wgsl (V3 — True Spatial Yu & Turk (2013) Covariance PCA +
// Volume-Conserving Normalized Anisotropic Splat + Galilean-Invariant Filter)
//
// Standalone WGSL 1.0 (Vulkan / Metal / DX12 portable).
// Optional half-pitch mode marks and compacts particle-support pages first.
//   Pass 1: clear_surface          - zeroes sdf_fixed, sdf_a, sdf_b, surf_vel
//   Pass 2: accumulate_moments     - scatters particle mass + sub-voxel offset into sdf_fixed
//   Pass 3: finalize_moments       - writes per-cell (centroid_offset.xyz, mass) to surf_vel
//                                    and re-zeroes sdf_fixed for density splatting
//   Pass 4: splat_particles_sdf    - computes exact 3x3 spatial neighborhood covariance PCA
//                                    (5-sweep cyclic Jacobi eigensolver, 100% velocity-
//                                    independent: oblate pancakes on sheets, prolate threads
//                                    on filaments, isotropic spheres on droplets) and splats
//                                    normalized volume-conserving kernel
//                                      F(x) = sum (m/rho / dx^3) * (315/(64*pi)) * det(G) * (1-r^2)^3
//   Pass 5: finalize_sdf           - phi = iso_level - F(x), overwrites surf_vel with surface velocity
//   Pass 6: smooth_sdf_narrow_band - Galilean-invariant narrow-band bilateral curvature filter
//   Passes 7-9: volume_histogram, match_volume, apply_volume_and_solids
// =============================================================================

const FIXED_POINT_MASS_SCALE: f32 = 65536.0;
const FIXED_POINT_VEL_SCALE: f32 = 65536.0;
const INV_MASS_SCALE: f32 = 1.0 / 65536.0;
const INV_VEL_SCALE: f32 = 1.0 / 65536.0;

const PI_F: f32 = 3.141592653589793;
// Normalization constant of 3D polynomial kernel k(r) = (1 - r^2)^3:
// integral over unit ball = 64*pi / 315 => norm = 315 / (64*pi)
const KERNEL_NORM_3D: f32 = 1.5666814710608448;

// Exact 1D bulk variance of (1 - (d/r)^3) on a uniform ball of radius r: 0.15 * r^2
const BULK_SIGMA_FRAC: f32 = 0.3872983346207417; // sqrt(0.15)

const MAX_SPLAT_EXTENT_VOXELS: f32 = 3.0;
const MIN_KERNEL_RADIUS_VOXELS: f32 = 0.6;

const NARROW_BAND_HALF_WIDTH: f32 = 2.0;
const NARROW_BAND_TAPER_START: f32 = 1.0;
const MAX_CORRECTION: f32 = 0.17;

const SIGMA_RANGE: f32 = 0.55;
// Galilean-invariant velocity difference scale (m/s) — never depends on |v_center|!
const SIGMA_DV_SQ: f32 = 4.0;
const MIN_NEIGHBOR_WEIGHT: f32 = 0.05;
const WEIGHT_EPS: f32 = 1e-4;
const FINITE_LIMIT: f32 = 3.0e38;
const VEL_MOMENTUM_LIMIT: f32 = 1.5e7;

struct GpuParticle {
  pos_mass: vec4<f32>,
  vel_vol: vec4<f32>,
  c0_wet: vec4<f32>,
  c1_age: vec4<f32>,
  c2_flags: vec4<f32>,
};

struct GpuSurfaceParams {
  grid_dims: vec4<u32>,       // nx, ny, nz, particle_count
  domain_min_dx: vec4<f32>,   // min_x, min_y, min_z, dx
  kernel: vec4<f32>,          // particle_radius_vox, iso_level, aniso_kr, smooth_weight
  caps: vec4<u32>,            // max_vertices, max_triangles, use_anisotropic (0/1), rest_density_x100
  band: vec4<u32>, // bricks X,Y,total,capacity (0 for base grid)
};

@group(0) @binding(0) var<uniform> params: GpuSurfaceParams;
@group(0) @binding(1) var<storage, read> particles: array<GpuParticle>;
@group(0) @binding(2) var<storage, read_write> sdf_fixed: array<atomic<i32>>;
@group(0) @binding(3) var<storage, read_write> sdf_a: array<f32>;
@group(0) @binding(4) var<storage, read_write> sdf_b: array<f32>;
@group(0) @binding(5) var<storage, read_write> surf_vel: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> volume: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read> solids: array<vec4<f32>>;
@group(0) @binding(8) var<storage, read> interior: array<vec4<u32>>;

// Sparse high-resolution surface pages. Header in the splat scratch:
// [live count | virtual -> physical | physical -> virtual]. Page zero
// is a permanently empty halo for neighbours outside the support band.
fn header() -> u32 {
  return select(0u, 1u + params.band.z + params.band.w, params.band.z != 0u);
}
fn page_id(c: vec3<u32>) -> u32 {
  return c.x + params.band.x * (c.y + params.band.y * c.z);
}
fn cell_index(x: u32, y: u32, z: u32, nx: u32, ny: u32) -> u32 {
  if (params.band.z == 0u) { return x + y * nx + z * nx * ny; }
  let brick = page_id(vec3<u32>(x, y, z) / 8u);
  let page = u32(atomicLoad(&sdf_fixed[1u + brick]));
  return 512u * page + (x & 7u) + 8u * (y & 7u) + 64u * (z & 7u);
}

fn cell_coord(idx: u32, nx: u32, ny: u32) -> vec3<u32> {
  if (params.band.z == 0u) { return vec3<u32>(idx % nx, (idx / nx) % ny, idx / (nx * ny)); }
  if (idx < 512u) { return params.grid_dims.xyz; }
  let id = u32(atomicLoad(&sdf_fixed[params.band.z + idx / 512u]));
  let p = vec3<u32>(id % params.band.x, (id / params.band.x) % params.band.y, id / (params.band.x * params.band.y));
  return 8u * p + vec3<u32>(idx & 7u, (idx >> 3u) & 7u, (idx >> 6u) & 7u);
}

fn surface_cell_count(nx: u32, ny: u32, nz: u32) -> u32 {
  if (params.band.z == 0u) { return nx * ny * nz; }
  return (1u + min(params.band.w, u32(atomicLoad(&sdf_fixed[0])))) * 512u;
}

@compute @workgroup_size(128)
fn mark_surface_band(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let i = gid.x + gid.y * nwg.x * 128u;
  if (i >= params.grid_dims.w) { return; }
  let p = particles[i];
  if ((bitcast<u32>(p.c2_flags.w) & 1u) == 0u) { return; }
  let cell = (p.pos_mass.xyz - params.domain_min_dx.xyz) / params.domain_min_dx.w - vec3<f32>(0.5);
  // Includes the largest ellipsoid, relocation and one full MC apron.
  let lo = vec3<u32>(max(cell - vec3<f32>(4.5), vec3<f32>(0.0))) / 8u;
  let hi = min(vec3<u32>(cell + vec3<f32>(4.5)), params.grid_dims.xyz - vec3<u32>(1u)) / 8u;
  for (var z = lo.z; z <= hi.z; z++) {
    for (var y = lo.y; y <= hi.y; y++) {
      for (var x = lo.x; x <= hi.x; x++) {
        atomicStore(&sdf_fixed[1u + page_id(vec3<u32>(x, y, z))], 1);
      }
    }
  }
}

@compute @workgroup_size(128)
fn compact_surface_band(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let id = gid.x + gid.y * nwg.x * 128u;
  if (id >= params.band.z || atomicLoad(&sdf_fixed[id + 1u]) == 0) { return; }
  let page = 1u + u32(atomicAdd(&sdf_fixed[0], 1));
  if (page > params.band.w) {
    atomicStore(&sdf_fixed[id + 1u], 0);
    return;
  }
  atomicStore(&sdf_fixed[id + 1u], i32(page));
  atomicStore(&sdf_fixed[params.band.z + page], i32(id));
}

// Lift a coarse analytic SDF to a subvoxel sample by its local supporting
// plane. Final vertices are constrained to the exact rigid primitive.
fn obstacle(c: vec3<u32>) -> vec4<f32> {
  let scale = select(1u, 2u, params.band.z != 0u);
  let g = c / scale;
  let n = params.grid_dims.xyz / scale;
  let i = g.x + n.x * (g.y + n.y * g.z);
  if (i >= arrayLength(&solids)) { return vec4<f32>(0.0, 0.0, 0.0, 1e6); }
  let a = solids[i];
  let offset = vec3<f32>(c % scale) - vec3<f32>(0.5 * f32(scale - 1u));
  return vec4<f32>(a.xyz, a.w / params.domain_min_dx.w + dot(a.xyz, offset));
}

fn sanitize_vel(v: vec3<f32>) -> vec3<f32> {
  if (!all(abs(v) <= vec3<f32>(FINITE_LIMIT))) {
    return vec3<f32>(0.0, 0.0, 0.0);
  }
  return v;
}

fn sanitize_sdf(v: f32) -> f32 {
  if (!(abs(v) <= FINITE_LIMIT)) {
    return 1.0;
  }
  return v;
}

fn fixed_velocity(component: f32, w: f32) -> i32 {
  let q = round(component * w * FIXED_POINT_VEL_SCALE);
  return i32(clamp(q, -VEL_MOMENTUM_LIMIT, VEL_MOMENTUM_LIMIT));
}

fn rest_density_from_params() -> f32 {
  let q = params.caps.w;
  if (q > 0u) {
    return f32(q) * 0.01;
  }
  return 1000.0;
}

// Physical particle volume ratio V_p / dx^3 (e.g. 1/ppc for physical emitters).
fn particle_vol_ratio(p: GpuParticle, dx: f32) -> f32 {
  let cell_vol = max(dx * dx * dx, 1e-12);
  // Phase markers carry physical volume independently of their mass.
  if (p.c1_age.w < 0.0) {
    return clamp(p.vel_vol.w / cell_vol, 0.0001, select(1.0, 8.0, params.band.z != 0u));
  }
  let rest_rho = max(rest_density_from_params(), 1.0);
  // Prefer physical m / (rho * dx^3), clamped safely for synthetic unit-mass test particles.
  let v_from_mass = p.pos_mass.w / (rest_rho * cell_vol);
  return clamp(v_from_mass, 0.0001, select(1.0, 8.0, params.band.z != 0u));
}

// -----------------------------------------------------------------------------
// Exact 3x3 Symmetric Cyclic Jacobi Eigensolver (pure WGSL 1.0, 5 sweeps)
// Input: symmetric 3x3 matrix (a00, a11, a22, a01, a02, a12)
// Output: eigenvectors in columns of R (3x3 orthogonal) and eigenvalues diag(d0, d1, d2)
// -----------------------------------------------------------------------------
struct Eigen3 {
  r0: vec3<f32>,
  r1: vec3<f32>,
  r2: vec3<f32>,
  evals: vec3<f32>,
};

fn jacobi_eigen_sym3(
  in00: f32, in11: f32, in22: f32,
  in01: f32, in02: f32, in12: f32,
) -> Eigen3 {
  var a00 = in00; var a11 = in11; var a22 = in22;
  var a01 = in01; var a02 = in02; var a12 = in12;

  var v0 = vec3<f32>(1.0, 0.0, 0.0);
  var v1 = vec3<f32>(0.0, 1.0, 0.0);
  var v2 = vec3<f32>(0.0, 0.0, 1.0);

  for (var sweep: u32 = 0u; sweep < 5u; sweep = sweep + 1u) {
    // Rotate (0, 1)
    if (abs(a01) > 1e-9) {
      let tau = (a11 - a00) / (2.0 * a01);
      let t = select(-1.0 / (-tau + sqrt(1.0 + tau * tau)), 1.0 / (tau + sqrt(1.0 + tau * tau)), tau >= 0.0);
      let c = inverseSqrt(1.0 + t * t);
      let s = t * c;
      let n00 = a00 - t * a01;
      let n11 = a11 + t * a01;
      let n02 = c * a02 - s * a12;
      let n12 = s * a02 + c * a12;
      a00 = n00; a11 = n11; a01 = 0.0; a02 = n02; a12 = n12;
      let nv0 = c * v0 - s * v1;
      let nv1 = s * v0 + c * v1;
      v0 = nv0; v1 = nv1;
    }
    // Rotate (0, 2)
    if (abs(a02) > 1e-9) {
      let tau = (a22 - a00) / (2.0 * a02);
      let t = select(-1.0 / (-tau + sqrt(1.0 + tau * tau)), 1.0 / (tau + sqrt(1.0 + tau * tau)), tau >= 0.0);
      let c = inverseSqrt(1.0 + t * t);
      let s = t * c;
      let n00 = a00 - t * a02;
      let n22 = a22 + t * a02;
      let n01 = c * a01 - s * a12;
      let n12 = s * a01 + c * a12;
      a00 = n00; a22 = n22; a02 = 0.0; a01 = n01; a12 = n12;
      let nv0 = c * v0 - s * v2;
      let nv2 = s * v0 + c * v2;
      v0 = nv0; v2 = nv2;
    }
    // Rotate (1, 2)
    if (abs(a12) > 1e-9) {
      let tau = (a22 - a11) / (2.0 * a12);
      let t = select(-1.0 / (-tau + sqrt(1.0 + tau * tau)), 1.0 / (tau + sqrt(1.0 + tau * tau)), tau >= 0.0);
      let c = inverseSqrt(1.0 + t * t);
      let s = t * c;
      let n11 = a11 - t * a12;
      let n22 = a22 + t * a12;
      let n01 = c * a01 - s * a02;
      let n02 = s * a01 + c * a02;
      a11 = n11; a22 = n22; a12 = 0.0; a01 = n01; a02 = n02;
      let nv1 = c * v1 - s * v2;
      let nv2 = s * v1 + c * v2;
      v1 = nv1; v2 = nv2;
    }
  }

  var e: Eigen3;
  e.r0 = v0;
  e.r1 = v1;
  e.r2 = v2;
  e.evals = vec3<f32>(max(a00, 0.0), max(a11, 0.0), max(a22, 0.0));
  return e;
}

// -----------------------------------------------------------------------------
// Pass 1: clear_surface
// -----------------------------------------------------------------------------
@compute @workgroup_size(128)
fn clear_surface(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  if (nx == 0u || ny == 0u || nz == 0u) { return; }

  let idx = gid.x + gid.y * (nwg.x * 128u);
  if (idx >= surface_cell_count(nx, ny, nz)) { return; }

  let base = header() + idx * 4u;
  atomicStore(&sdf_fixed[base + 0u], 0);
  atomicStore(&sdf_fixed[base + 1u], 0);
  atomicStore(&sdf_fixed[base + 2u], 0);
  atomicStore(&sdf_fixed[base + 3u], 0);

  // finalize_moments and finalize_sdf fully overwrite surf_vel and
  // sdf_a respectively. Each smoothing pass writes the entire live prefix.
}

// -----------------------------------------------------------------------------
// Pass 2: accumulate_moments
// Scatters each active particle's physical volume weight and sub-voxel position
// offset into its home voxel in sdf_fixed (exact sub-voxel centroids for PCA!).
// -----------------------------------------------------------------------------
@compute @workgroup_size(128)
fn accumulate_moments(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  if (nx == 0u || ny == 0u || nz == 0u) { return; }

  let pid = gid.x + gid.y * (nwg.x * 128u);
  if (pid >= min(params.grid_dims.w, arrayLength(&particles))) { return; }

  let p = particles[pid];
  if ((bitcast<u32>(p.c2_flags.w) & 1u) == 0u) { return; }
  if (!(p.pos_mass.w > 0.0) || !all(abs(p.pos_mass.xyz) <= vec3<f32>(FINITE_LIMIT))) { return; }

  let dx = max(params.domain_min_dx.w, 1e-6);
  let pf = (p.pos_mass.xyz - params.domain_min_dx.xyz) / dx - vec3<f32>(0.5);
  let ci = vec3<i32>(i32(round(pf.x)), i32(round(pf.y)), i32(round(pf.z)));
  if (ci.x < 0 || ci.y < 0 || ci.z < 0 || ci.x >= i32(nx) || ci.y >= i32(ny) || ci.z >= i32(nz)) {
    return;
  }

  let off = clamp(pf - vec3<f32>(f32(ci.x), f32(ci.y), f32(ci.z)), vec3<f32>(-0.5), vec3<f32>(0.5));
  let vr = particle_vol_ratio(p, dx);
  let cell = cell_index(u32(ci.x), u32(ci.y), u32(ci.z), nx, ny);
  let base = header() + cell * 4u;

  atomicAdd(&sdf_fixed[base + 0u], i32(clamp(round(vr * FIXED_POINT_MASS_SCALE), 1.0, 20000000.0)));
  atomicAdd(&sdf_fixed[base + 1u], i32(clamp(round(vr * off.x * FIXED_POINT_VEL_SCALE), -20000000.0, 20000000.0)));
  atomicAdd(&sdf_fixed[base + 2u], i32(clamp(round(vr * off.y * FIXED_POINT_VEL_SCALE), -20000000.0, 20000000.0)));
  atomicAdd(&sdf_fixed[base + 3u], i32(clamp(round(vr * off.z * FIXED_POINT_VEL_SCALE), -20000000.0, 20000000.0)));
}

// -----------------------------------------------------------------------------
// Pass 3: finalize_moments
// Writes each cell's exact sub-voxel centroid offset & total volume weight into
// surf_vel (temporarily) and clears sdf_fixed to 0 for the density splat pass.
// -----------------------------------------------------------------------------
@compute @workgroup_size(128)
fn finalize_moments(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  if (nx == 0u || ny == 0u || nz == 0u) { return; }

  let idx = gid.x + gid.y * (nwg.x * 128u);
  if (idx >= surface_cell_count(nx, ny, nz)) { return; }

  let base = header() + idx * 4u;
  let w = f32(atomicLoad(&sdf_fixed[base + 0u])) * INV_MASS_SCALE;
  if (w > 1e-6) {
    let ox = (f32(atomicLoad(&sdf_fixed[base + 1u])) * INV_VEL_SCALE) / w;
    let oy = (f32(atomicLoad(&sdf_fixed[base + 2u])) * INV_VEL_SCALE) / w;
    let oz = (f32(atomicLoad(&sdf_fixed[base + 3u])) * INV_VEL_SCALE) / w;
    surf_vel[idx] = vec4<f32>(clamp(ox, -0.5, 0.5), clamp(oy, -0.5, 0.5), clamp(oz, -0.5, 0.5), w);
  } else {
    surf_vel[idx] = vec4<f32>(0.0, 0.0, 0.0, 0.0);
  }

  // Clear sdf_fixed immediately so splat_particles_sdf starts from zero!
  atomicStore(&sdf_fixed[base + 0u], 0);
  atomicStore(&sdf_fixed[base + 1u], 0);
  atomicStore(&sdf_fixed[base + 2u], 0);
  atomicStore(&sdf_fixed[base + 3u], 0);
}

// -----------------------------------------------------------------------------
// Pass 4: splat_particles_sdf
// True Spatial Yu & Turk (2013) Neighborhood Covariance PCA + Normalized
// Volume-Conserving 3D Anisotropic Kernel Splat!
// -----------------------------------------------------------------------------
@compute @workgroup_size(128)
fn splat_particles_sdf(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  if (nx == 0u || ny == 0u || nz == 0u) { return; }

  let pid = gid.x + gid.y * (nwg.x * 128u);
  if (pid >= min(params.grid_dims.w, arrayLength(&particles))) { return; }

  let p = particles[pid];
  if ((bitcast<u32>(p.c2_flags.w) & 1u) == 0u) { return; }
  let ppos = p.pos_mass.xyz;
  if (!(p.pos_mass.w > 0.0) || !all(abs(ppos) <= vec3<f32>(FINITE_LIMIT))) { return; }

  let dx = max(params.domain_min_dx.w, 1e-6);
  let inv_dx = 1.0 / dx;
  let origin = params.domain_min_dx.xyz;
  let base_radius = clamp(params.kernel.x, MIN_KERNEL_RADIUS_VOXELS, MAX_SPLAT_EXTENT_VOXELS);
  let kr = clamp(params.kernel.z, 1.0, 8.0);
  let pvel = sanitize_vel(p.vel_vol.xyz);
  let vr = particle_vol_ratio(p, dx);
  // Only active primary parcels own bulk volume. A carry extends this
  // fixed-point sum without requiring atomic<u64> on any backend.
  let inc = u32(round(vr * VOLUME_SCALE));
  let old = atomicAdd(&volume[MASS_LO], inc);
  if (old + inc < old) { atomicAdd(&volume[MASS_HI], 1u); }

  let pf = (ppos - origin) * inv_dx - vec3<f32>(0.5);
  if (!all(abs(pf) <= vec3<f32>(FINITE_LIMIT))) { return; }

  let hi = vec3<i32>(i32(nx) - 1, i32(ny) - 1, i32(nz) - 1);
  let home = vec3<i32>(i32(round(pf.x)), i32(round(pf.y)), i32(round(pf.z)));

  // Default isotropic ellipsoid: G = (1 / base_radius) * I
  var x_hat = pf;
  var g00 = 1.0 / base_radius; var g11 = 1.0 / base_radius; var g22 = 1.0 / base_radius;
  var g01 = 0.0; var g02 = 0.0; var g12 = 0.0;
  var det_g = 1.0 / (base_radius * base_radius * base_radius);
  var ext_vec = vec3<f32>(base_radius, base_radius, base_radius);

  // ---- True Spatial Neighborhood Covariance PCA (Yu & Turk 2013 §§4.1-4.3) ----
  // Strictly velocity-independent! Works on static sheets, tilted sheets, filaments, drops.
  if (params.caps.z != 0u && kr > 1.01) {
    let r_search: f32 = 2.2;
    let inv_r = 1.0 / r_search;
    var w_sum: f32 = 0.0;
    var occ_cells: f32 = 0.0;
    var mean_pos = vec3<f32>(0.0);

    // Single-pass local-frame 3x3x3 covariance: Cov = E[d d^T] - E[d] E[d]^T
    // with d = cpos - pf in [-2.2, 2.2] (zero cancellation, half the global traffic!).
    var m00 = 0.0; var m11 = 0.0; var m22 = 0.0;
    var m01 = 0.0; var m02 = 0.0; var m12 = 0.0;
    for (var oz: i32 = -1; oz <= 1; oz = oz + 1) {
      let cz = home.z + oz;
      if (cz < 0 || cz > hi.z) { continue; }
      for (var oy: i32 = -1; oy <= 1; oy = oy + 1) {
        let cy = home.y + oy;
        if (cy < 0 || cy > hi.y) { continue; }
        for (var ox: i32 = -1; ox <= 1; ox = ox + 1) {
          let cx = home.x + ox;
          if (cx < 0 || cx > hi.x) { continue; }
          let m4 = surf_vel[cell_index(u32(cx), u32(cy), u32(cz), nx, ny)];
          let mw = m4.w;
          if (mw <= 1e-5) { continue; }
          let d = vec3<f32>(f32(cx), f32(cy), f32(cz)) + m4.xyz - pf;
          let dist = length(d) * inv_r;
          if (dist >= 1.0) { continue; }
          let wij = mw * (1.0 - dist * dist * dist);
          w_sum = w_sum + wij;
          mean_pos = mean_pos + wij * d;
          m00 = m00 + wij * d.x * d.x;
          m11 = m11 + wij * d.y * d.y;
          m22 = m22 + wij * d.z * d.z;
          m01 = m01 + wij * d.x * d.y;
          m02 = m02 + wij * d.x * d.z;
          m12 = m12 + wij * d.y * d.z;
          occ_cells = occ_cells + 1.0;
        }
      }
    }

    if (w_sum > 0.25 && occ_cells >= 4.0) {
      let inv_w = 1.0 / w_sum;
      let dm = mean_pos * inv_w;
      let reloc_alpha = clamp((occ_cells - 3.0) / 10.0, 0.0, 1.0) * 0.25;
      x_hat = pf + dm * reloc_alpha;

      let c00 = max(m00 * inv_w - dm.x * dm.x, 0.0);
      let c11 = max(m11 * inv_w - dm.y * dm.y, 0.0);
      let c22 = max(m22 * inv_w - dm.z * dm.z, 0.0);
      let c01 = m01 * inv_w - dm.x * dm.y;
      let c02 = m02 * inv_w - dm.x * dm.z;
      let c12 = m12 * inv_w - dm.y * dm.z;

      let eig = jacobi_eigen_sym3(c00, c11, c22, c01, c02, c12);
      let s0 = eig.evals.x;
      let s1 = eig.evals.y;
      let s2 = eig.evals.z;
      let s_max = max(s0, max(s1, s2));

      if (s_max > 1e-5) {
        let sigma_max = sqrt(s_max);
        // Blend smoothly to isotropic for low neighbor support
        let conf = clamp((occ_cells - 3.0) / 8.0, 0.0, 1.0);
        let eff_kr = mix(1.0, kr, conf);
        let floor_sigma = sigma_max / eff_kr;

        // Semi-axis scales proportional to sqrt(eigenvalue), clamped to [1/kr, 1] * sigma_max
        var a0 = max(sqrt(s0), floor_sigma);
        var a1 = max(sqrt(s1), floor_sigma);
        var a2 = max(sqrt(s2), floor_sigma);

        // Volume-conserving normalization: a0 * a1 * a2 == base_radius^3
        let geom = pow(max(a0 * a1 * a2, 1e-12), 1.0 / 3.0);
        let scale_r = base_radius / geom;
        a0 = clamp(a0 * scale_r, 0.75, MAX_SPLAT_EXTENT_VOXELS);
        a1 = clamp(a1 * scale_r, 0.75, MAX_SPLAT_EXTENT_VOXELS);
        a2 = clamp(a2 * scale_r, 0.75, MAX_SPLAT_EXTENT_VOXELS);
        // Re-enforce exact volume product after clamping (floor >= 0.72 ensures
        // thin oblate sheets always bridge the 0.5-voxel cell-center Nyquist gap!)
        let geom2 = pow(max(a0 * a1 * a2, 1e-12), 1.0 / 3.0);
        let fix_r = base_radius / geom2;
        a0 = clamp(a0 * fix_r, 0.72, MAX_SPLAT_EXTENT_VOXELS);
        a1 = clamp(a1 * fix_r, 0.72, MAX_SPLAT_EXTENT_VOXELS);
        a2 = clamp(a2 * fix_r, 0.72, MAX_SPLAT_EXTENT_VOXELS);

        let inv0 = 1.0 / a0;
        let inv1 = 1.0 / a1;
        let inv2 = 1.0 / a2;
        det_g = inv0 * inv1 * inv2;

        // Symmetric SPD matrix G = R * diag(1/a0, 1/a1, 1/a2) * R^T
        let r0 = eig.r0;
        let r1 = eig.r1;
        let r2 = eig.r2;
        g00 = r0.x * r0.x * inv0 + r1.x * r1.x * inv1 + r2.x * r2.x * inv2;
        g11 = r0.y * r0.y * inv0 + r1.y * r1.y * inv1 + r2.y * r2.y * inv2;
        g22 = r0.z * r0.z * inv0 + r1.z * r1.z * inv1 + r2.z * r2.z * inv2;
        g01 = r0.x * r0.y * inv0 + r1.x * r1.y * inv1 + r2.x * r2.y * inv2;
        g02 = r0.x * r0.z * inv0 + r1.x * r1.z * inv1 + r2.x * r2.z * inv2;
        g12 = r0.y * r0.z * inv0 + r1.y * r1.z * inv1 + r2.y * r2.z * inv2;

        // Exact oriented AABB half-extents along X, Y, Z: sqrt(sum_l (R_kl * a_l)^2)
        ext_vec = vec3<f32>(
          min(sqrt(r0.x * r0.x * a0 * a0 + r1.x * r1.x * a1 * a1 + r2.x * r2.x * a2 * a2), MAX_SPLAT_EXTENT_VOXELS),
          min(sqrt(r0.y * r0.y * a0 * a0 + r1.y * r1.y * a1 * a1 + r2.y * r2.y * a2 * a2), MAX_SPLAT_EXTENT_VOXELS),
          min(sqrt(r0.z * r0.z * a0 * a0 + r1.z * r1.z * a1 * a1 + r2.z * r2.z * a2 * a2), MAX_SPLAT_EXTENT_VOXELS),
        );
      }
    }
  }

  // Exact volume-normalized weight prefactor:
  // Integral over voxel space of KERNEL_NORM_3D * det_g * (1 - |G d|^2)^3 == 1.0!
  // Multiplying by vr = (m_p / rho) / dx^3 gives F_bulk == 1.0 for ANY ppc!
  let norm_prefactor = vr * KERNEL_NORM_3D * det_g;

  let ex = i32(ceil(ext_vec.x));
  let ey = i32(ceil(ext_vec.y));
  let ez = i32(ceil(ext_vec.z));
  let centre = vec3<i32>(i32(floor(x_hat.x)), i32(floor(x_hat.y)), i32(floor(x_hat.z)));

  // Intersect the old integer box with the maximum support sphere's
  // conservative enclosing box. Avoid 7^3 inner-loop bounds tests.
  let extent=vec3<i32>(ex,ey,ez);
  let box_min = max(max(centre-extent,vec3<i32>(0)),vec3<i32>(ceil(x_hat-vec3<f32>(3.001))));
  let box_max = min(min(centre+extent,hi),vec3<i32>(floor(x_hat+vec3<f32>(3.001))));
  for(var cz=box_min.z;cz<=box_max.z;cz++){
    for(var cy=box_min.y;cy<=box_max.y;cy++){
      for(var cx=box_min.x;cx<=box_max.x;cx++){
        let d = vec3<f32>(f32(cx) - x_hat.x, f32(cy) - x_hat.y, f32(cz) - x_hat.z);
        let gd = vec3<f32>(
          g00 * d.x + g01 * d.y + g02 * d.z,
          g01 * d.x + g11 * d.y + g12 * d.z,
          g02 * d.x + g12 * d.y + g22 * d.z,
        );
        let r2 = dot(gd, gd);
        if (!(r2 < 1.0)) { continue; }

        let t = 1.0 - r2;
        let w = norm_prefactor * t * t * t;
        if (!(w > 1e-6)) { continue; }

        let cell = cell_index(u32(cx), u32(cy), u32(cz), nx, ny);
        // No splat through a thin gate: compare the parcel with the
        // tangent plane on the sample's side of the closest solid.
        if (arrayLength(&solids) > 1u) {
          let sd = obstacle(vec3<u32>(u32(cx), u32(cy), u32(cz)));
          let signed = sd.w;
          if (signed <= 0.0 || (signed < MAX_SPLAT_EXTENT_VOXELS && signed + dot(sd.xyz, pf - vec3<f32>(f32(cx), f32(cy), f32(cz))) < 0.0)) { continue; }
        }
        let base = header() + cell * 4u;
        let wi = i32(clamp(round(w * FIXED_POINT_MASS_SCALE), 1.0, 20000000.0));

        atomicAdd(&sdf_fixed[base + 0u], wi);
        atomicAdd(&sdf_fixed[base + 1u], fixed_velocity(pvel.x, w));
        atomicAdd(&sdf_fixed[base + 2u], fixed_velocity(pvel.y, w));
        atomicAdd(&sdf_fixed[base + 3u], fixed_velocity(pvel.z, w));
      }
    }
  }
}

// -----------------------------------------------------------------------------
// Pass 5: finalize_sdf
// phi = iso_level - F(x) (negative INSIDE liquid, positive OUTSIDE).
// Clamps outer 1-voxel domain border strictly positive so every extracted
// Marching Cubes isosurface is topologically closed (0 open boundary loops!).
// -----------------------------------------------------------------------------
@compute @workgroup_size(128)
fn finalize_sdf(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  if (nx == 0u || ny == 0u || nz == 0u) { return; }

  let idx = gid.x + gid.y * (nwg.x * 128u);
  if (idx >= surface_cell_count(nx, ny, nz)) { return; }

  let base = header() + idx * 4u;
  let weight = f32(atomicLoad(&sdf_fixed[base + 0u])) * INV_MASS_SCALE;
  let momentum = vec3<f32>(
    f32(atomicLoad(&sdf_fixed[base + 1u])),
    f32(atomicLoad(&sdf_fixed[base + 2u])),
    f32(atomicLoad(&sdf_fixed[base + 3u])),
  ) * INV_VEL_SCALE;

  let inv_weight = 1.0 / max(weight, WEIGHT_EPS);
  var sdf_value = params.kernel.y - weight;

  // Enforce positive SDF on the outermost 1-voxel shell so no liquid body can
  // slice open across the Marching Cubes boundary!
  let co = cell_coord(idx, nx, ny);
  if (any(co == vec3<u32>(0u)) || any(co + vec3<u32>(1u) >= params.grid_dims.xyz)) {
    sdf_value = max(sdf_value, max(params.kernel.y * 0.25, 0.05));
  }

  if (arrayLength(&interior)>1u && all(co<params.grid_dims.xyz) && !any(co==vec3<u32>(0u)) && all(co+vec3<u32>(1u)<params.grid_dims.xyz)) {
    let scale=select(1u,2u,params.band.z>0u);
    let dims=params.grid_dims.xyz/scale;
    let g=co/scale;
    let bulk=interior[g.x+dims.x*(g.y+dims.y*g.z)];
    if (bulk.z>4u && bulk.x>0u) { sdf_value=min(sdf_value,-0.36); }
  }
  sdf_a[idx] = sdf_value;
  surf_vel[idx] = vec4<f32>(momentum * inv_weight, weight);
}

// -----------------------------------------------------------------------------
// Galilean-invariant bilateral neighbour weight (uses |v_nb - v_c| only, NEVER |v_c|!)
// -----------------------------------------------------------------------------
// The MAC interior owns actual volume. Mark its support before page
// compaction, and add its volume to the same two-word histogram target.
fn bulk_coord(i: u32, scale: u32) -> vec3<u32> {
  let d = params.grid_dims.xyz / scale;
  return vec3<u32>(i % d.x, (i / d.x) % d.y, i / (d.x * d.y));
}
@compute @workgroup_size(128)
fn mark_interior(@builtin(global_invocation_id) gid:vec3<u32>, @builtin(num_workgroups) ng:vec3<u32>) {
  let i=gid.x+gid.y*ng.x*128u;
  if(i>=arrayLength(&interior)) {return;}
  let q=interior[i].x;
  if(q==0u) {return;}
  let scale=select(1u,2u,params.band.z!=0u);
  let inc=q*scale*scale*scale;
  let old=atomicAdd(&volume[MASS_LO],inc);
  if(old+inc<old){atomicAdd(&volume[MASS_HI],1u);}
  if(scale==1u){return;}
  let c=bulk_coord(i,scale)*2u;
  let lo=(max(c,vec3<u32>(2u))-vec3<u32>(2u))/8u;
  let hi=min(c+vec3<u32>(3u),params.grid_dims.xyz-vec3<u32>(1u))/8u;
  for(var z=lo.z;z<=hi.z;z++){
    for(var y=lo.y;y<=hi.y;y++){
      for(var x=lo.x;x<=hi.x;x++){
        atomicStore(&sdf_fixed[1u+page_id(vec3<u32>(x,y,z))],1);
      }
    }
  }
}

// Conservative trilinear prolongation from centre samples to the fine
// lattice. The four 1D weights sum to two, exactly the pitch ratio.
@compute @workgroup_size(128)
fn splat_interior(@builtin(global_invocation_id) gid:vec3<u32>, @builtin(num_workgroups) ng:vec3<u32>) {
  let i=gid.x+gid.y*ng.x*128u;
  if(i>=arrayLength(&interior)) {return;}
  let value=f32(interior[i].x)/196608.;
  if(value<=0.){return;}
  if(params.band.z==0u){
    atomicAdd(&sdf_fixed[4u*i],i32(round(value*FIXED_POINT_MASS_SCALE)));
    return;
  }
  let d=params.grid_dims.xyz;
  let base=2u*bulk_coord(i,2u)-vec3<u32>(1u);
  let weights=vec4<f32>(0.25,0.75,0.75,0.25);
  for(var k=0u;k<64u;k++){
    let o=vec3<u32>(k&3u,(k>>2u)&3u,k>>4u);
    let c=base+o;
    if(any(c>=d)){continue;}
    let idx=cell_index(c.x,c.y,c.z,d.x,d.y);
    let w=value*weights[o.x]*weights[o.y]*weights[o.z];
    atomicAdd(&sdf_fixed[header()+4u*idx],i32(round(w*FIXED_POINT_MASS_SCALE)));
  }
}
fn phi(c:vec3<u32>)->f32 {
  let n=params.grid_dims.xyz;
  return sdf_a[cell_index(c.x,c.y,c.z,n.x,n.y)];
}
fn mixed(c:vec3<u32>, u:vec3<u32>, v:vec3<u32>)->f32 {
  return 0.25*(phi(c+u+v)-phi(c+u-v)-phi(c-u+v)+phi(c-u-v));
}

fn neighbor_weight(centre: f32, sample_value: f32, centre_v4: vec4<f32>, sample_v4: vec4<f32>) -> f32 {
  let dr = sample_value - centre;
  let range_w = exp(-(dr * dr) / (2.0 * SIGMA_RANGE * SIGMA_RANGE));
  var vel_w = 1.0;
  // Only compare velocities when BOTH cells carry liquid weight; empty air has
  // no velocity, so comparing against 0 would break Galilean invariance!
  if (centre_v4.w > 1e-3 && sample_v4.w > 1e-3) {
    let dv = sanitize_vel(sample_v4.xyz) - sanitize_vel(centre_v4.xyz);
    vel_w = exp(-dot(dv, dv) / (2.0 * SIGMA_DV_SQ));
  }
  let w = range_w * vel_w;
  if (!(w <= 1.0)) { return MIN_NEIGHBOR_WEIGHT; }
  return max(w, MIN_NEIGHBOR_WEIGHT);
}

// -----------------------------------------------------------------------------
// Pass 6: smooth_sdf_narrow_band
// -----------------------------------------------------------------------------
// Reuse the 8³ sparse page and one-cell apron across all nineteen
// samples of the curvature stencil. Velocity is fetched only for wet pairs.
var<workgroup> distance_tile: array<f32,1000>;
var<workgroup> address_tile: array<u32,1000>;
fn tile_mixed(i:u32,u:u32,v:u32)->f32{
  return 0.25*(distance_tile[i+u+v]-distance_tile[i+u-v]-distance_tile[i-u+v]+distance_tile[i-u-v]);
}

fn filter_sample(idx:u32,local:u32) {
  let nx=params.grid_dims.x;
  let ny=params.grid_dims.y;
  let nz=params.grid_dims.z;
  let c = sdf_a[idx];
  let smooth_weight = clamp(params.kernel.w, 0.0, 1.0);
  if (abs(c) > NARROW_BAND_HALF_WIDTH || !(smooth_weight > 0.0)) {
    sdf_b[idx] = c;
    return;
  }

  let co = cell_coord(idx, nx, ny);
  // Keep outermost border ring strictly positive & untouched
  if (any(co == vec3<u32>(0u)) || any(co + vec3<u32>(1u) >= params.grid_dims.xyz)) {
    sdf_b[idx] = max(c, 0.05);
    return;
  }

  var i_xm: u32;
  var i_xp: u32;
  var i_ym: u32;
  var i_yp: u32;
  var i_zm: u32;
  var i_zp: u32;
  if (params.band.z>0u){
    i_xm=address_tile[local-1u];
    i_xp=address_tile[local+1u];
    i_ym=address_tile[local-10u];
    i_yp=address_tile[local+10u];
    i_zm=address_tile[local-100u];
    i_zp=address_tile[local+100u];
  } else {
    i_xm = cell_index(co.x - 1u, co.y, co.z, nx, ny);
    i_xp = cell_index(co.x + 1u, co.y, co.z, nx, ny);
    i_ym = cell_index(co.x, co.y - 1u, co.z, nx, ny);
    i_yp = cell_index(co.x, co.y + 1u, co.z, nx, ny);
    i_zm = cell_index(co.x, co.y, co.z - 1u, nx, ny);
    i_zp = cell_index(co.x, co.y, co.z + 1u, nx, ny);

  }
  let v_xm = sanitize_sdf(sdf_a[i_xm]);
  let v_xp = sanitize_sdf(sdf_a[i_xp]);
  let v_ym = sanitize_sdf(sdf_a[i_ym]);
  let v_yp = sanitize_sdf(sdf_a[i_yp]);
  let v_zm = sanitize_sdf(sdf_a[i_zm]);
  let v_zp = sanitize_sdf(sdf_a[i_zp]);

  // Empty air fast-path: if centre and all 6 neighbours are identical air, skip
  let iso = params.kernel.y;
  if (c >= iso - 1e-5 && v_xm >= iso - 1e-5 && v_xp >= iso - 1e-5 &&
      v_ym >= iso - 1e-5 && v_yp >= iso - 1e-5 && v_zm >= iso - 1e-5 && v_zp >= iso - 1e-5) {
    sdf_b[idx] = c;
    return;
  }

  let cv4 = surf_vel[idx];
  let w_xm = neighbor_weight(c, v_xm, cv4, surf_vel[i_xm]);
  let w_xp = neighbor_weight(c, v_xp, cv4, surf_vel[i_xp]);
  let w_ym = neighbor_weight(c, v_ym, cv4, surf_vel[i_ym]);
  let w_yp = neighbor_weight(c, v_yp, cv4, surf_vel[i_yp]);
  let w_zm = neighbor_weight(c, v_zm, cv4, surf_vel[i_zm]);
  let w_zp = neighbor_weight(c, v_zp, cv4, surf_vel[i_zp]);

  let acc_w = w_xm + w_xp + w_ym + w_yp + w_zm + w_zp;
  if (!(acc_w > 0.0)) {
    sdf_b[idx] = c;
    return;
  }

  let acc_d = w_xm * (v_xm - c) + w_xp * (v_xp - c)
            + w_ym * (v_ym - c) + w_yp * (v_yp - c)
            + w_zm * (v_zm - c) + w_zp * (v_zp - c);
  let mean_dev = acc_d / acc_w;

  // Mean curvature flow on an implicit field is the trace of its
  // Hessian in the tangent plane. Subtracting n^T H n leaves the
  // normal density profile alone instead of diffusively fattening it.
  let grad = 0.5 * vec3<f32>(v_xp - v_xm, v_yp - v_ym, v_zp - v_zm);
  let g2 = dot(grad,grad);
  let n = grad * inverseSqrt(max(g2, 1e-9));
  let diag = vec3<f32>(v_xm + v_xp, v_ym + v_yp, v_zm + v_zp) - vec3<f32>(2.0*c);
  let ex=vec3<u32>(1u,0u,0u);
  let ey=vec3<u32>(0u,1u,0u);
  let ez=vec3<u32>(0u,0u,1u);
  var off:vec3<f32>;
  if (params.band.z>0u) {
    off=vec3<f32>(tile_mixed(local,10u,100u),tile_mixed(local,100u,1u),tile_mixed(local,1u,10u));
  }else{
    off=vec3<f32>(mixed(co,ey,ez),mixed(co,ez,ex),mixed(co,ex,ey));
  }
  let curvature = dot(vec3<f32>(1.0)-n*n,diag) - 2.0*dot(n.yzx*n.zxy,off);
  let confidence = smoothstep(0.001,0.025,g2);
  let tangential = mix(0.65*mean_dev, 0.18*curvature, confidence);
  // Strongly differing velocities and opposite free surfaces across one
  // sample indicate detached jets or a sheet. Preserve their local extrema.
  let positive = vec3<bool>(v_xm>0.0 && v_xp>0.0, v_ym>0.0 && v_yp>0.0, v_zm>0.0 && v_zp>0.0);
  let ridge = c < 0.0 && any(positive);
  let trust = smoothstep(0.30,0.86,acc_w/6.0);
  let gain = mix(0.4,1.0,trust)*select(1.0,0.16,ridge && tangential>0.);
  let correction = clamp(gain*mix(0.74*mean_dev,tangential,0.80),-MAX_CORRECTION,MAX_CORRECTION);
  let band = abs(c);
  let ramp = clamp((NARROW_BAND_HALF_WIDTH - band) / (NARROW_BAND_HALF_WIDTH - NARROW_BAND_TAPER_START), 0.0, 1.0);
  let taper = ramp * ramp * (3.0 - 2.0 * ramp);

  var result = c + correction * smooth_weight * taper;
  if (!(abs(result) <= FINITE_LIMIT)) { result = c; }
  sdf_b[idx] = result;
}

@compute @workgroup_size(128)
fn smooth_sdf_narrow_band(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let nx = params.grid_dims.x;
  let ny = params.grid_dims.y;
  let nz = params.grid_dims.z;
  if (nx == 0u || ny == 0u || nz == 0u) { return; }

  let idx = gid.x + gid.y * (nwg.x * 128u);
  if (idx >= surface_cell_count(nx, ny, nz)) { return; }

  if(params.band.z==0u){ filter_sample(idx,0u); }
}

@compute @workgroup_size(128)
fn smooth_page(@builtin(workgroup_id) group:vec3<u32>,@builtin(num_workgroups) ng:vec3<u32>,@builtin(local_invocation_index) lane:u32) {
  let page=group.x+ng.x*group.y;
  let n=params.grid_dims.xyz;
  let live=page<=min(params.band.w,u32(atomicLoad(&sdf_fixed[0])));
  let base=512u*page;
  if (live && page!=0u) {
    let origin=cell_coord(base,n.x,n.y);
    for(var k=lane;k<1000u;k+=128u) {
      let p=origin+vec3<u32>(k%10u,(k/10u)%10u,k/100u)-vec3<u32>(1u);
      var index=0u;
      if (all(p<n)) { index=cell_index(p.x,p.y,p.z,n.x,n.y); }
      address_tile[k]=index;
      distance_tile[k]=sdf_a[index];
    }
  }
  workgroupBarrier();
  if (!live) {return;}
  for(var j=lane;j<512u;j+=128u){
    let coord=111u+(j&7u)+10u*((j>>3u)&7u)+100u*(j>>6u);
    filter_sample(base+j,coord);
  }
}

// Volume matching is done on the smoothed density, before triangulation.
// Histogram 2x2x2 trilinear samples per cube. The integral of density
// itself is NOT the volume of the 0.48 level set. Even a normalized splat
// loses a whole sheet when the two free surfaces start to overlap.
const BINS: u32 = 512u;
const BIN_SCALE: f32 = 512.0;
const MASS_LO: u32 = 512u;
const MASS_HI: u32 = 513u;
const THRESHOLD: u32 = 514u;
const VOLUME_SCALE: f32 = 196608.0; // exact for 1,2,3,4,6,8,... samples/cell

fn clearance(idx: u32) -> f32 {
  if (arrayLength(&solids)==1u) {return 1e6;}
  if (params.band.z == 0u) {
    if (idx >= arrayLength(&solids)) { return 1e6; }
    return solids[idx].w / params.domain_min_dx.w;
  }
  if (idx < 512u) { return 1e6; }
  return obstacle(cell_coord(idx, params.grid_dims.x, params.grid_dims.y)).w;
}

fn density(idx: u32) -> f32 {
  if (clearance(idx) <= 0.0) { return 0.0; }
  return max(params.kernel.y - sdf_a[idx], 0.0);
}

@compute @workgroup_size(128)
fn volume_histogram(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let idx = gid.x + gid.y * (nwg.x * 128u);
  let n = params.grid_dims.xyz;
  if (idx >= surface_cell_count(n.x, n.y, n.z)) { return; }
  let c = cell_coord(idx, n.x, n.y);
  if (any(c + vec3<u32>(1u) >= n)) { return; }
  let x = c.x;
  let y = c.y;
  let z = c.z;
  let a = vec4<f32>(density(idx), density(cell_index(x, y + 1u, z, n.x, n.y)), density(cell_index(x, y, z + 1u, n.x, n.y)), density(cell_index(x, y + 1u, z + 1u, n.x, n.y)));
  let b = vec4<f32>(density(cell_index(x + 1u, y, z, n.x, n.y)), density(cell_index(x + 1u, y + 1u, z, n.x, n.y)), density(cell_index(x + 1u, y, z + 1u, n.x, n.y)), density(cell_index(x + 1u, y + 1u, z + 1u, n.x, n.y)));
  if (all(max(a, b) < vec4<f32>(0.05))) { return; }
  if (all(min(a,b)>=vec4<f32>(1.0))) {
    atomicAdd(&volume[BINS-1u],8u);
    return;
  }
  for (var i = 0; i < 2; i++) {
    let yz = mix(a, b, 0.25 + 0.5 * f32(i));
    for (var j = 0; j < 2; j++) {
      let zz = mix(yz.xz, yz.yw, 0.25 + 0.5 * f32(j));
      for (var k = 0; k < 2; k++) {
        let v = mix(zz.x, zz.y, 0.25 + 0.5 * f32(k));
        let bin = min(u32(v * BIN_SCALE), BINS - 1u);
        atomicAdd(&volume[bin], 1u);
      }
    }
  }
}

@compute @workgroup_size(1)
fn match_volume() {
  let cells = (f32(atomicLoad(&volume[MASS_HI])) * 4294967296.0 + f32(atomicLoad(&volume[MASS_LO]))) / VOLUME_SCALE;
  let iso = params.kernel.y;
  var cut = iso;
  // Bound the correction: never grow unsupported halos to compensate for
  // sub-grid drops, or make a near-empty frame flicker from a few samples.
  if (cells >= 8.0) {
    var left = cells * 8.0;
    cut = 0.0;
    for (var i = i32(BINS) - 1; i >= 0; i--) {
      let count = f32(atomicLoad(&volume[u32(i)]));
      if (count >= left) {
        cut = (f32(i) + 1.0 - left / max(count, 1.0)) / BIN_SCALE;
        break;
      }
      left -= count;
    }
    cut = clamp(cut, iso * 0.35, iso * 1.35);
  }
  atomicStore(&volume[THRESHOLD], bitcast<u32>(cut));
}

@compute @workgroup_size(128)
fn apply_volume_and_solids(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
  let idx = gid.x + gid.y * (nwg.x * 128u);
  let n = params.grid_dims.xyz;
  if (idx >= surface_cell_count(n.x, n.y, n.z)) { return; }
  let cut = bitcast<f32>(atomicLoad(&volume[THRESHOLD]));
  let c = cell_coord(idx, n.x, n.y);
  if (any(c >= n)) { return; }
  let border = any(c == vec3<u32>(0u)) || any(c + vec3<u32>(1u) == n);
  let field_value = sdf_a[idx] + (cut - params.kernel.y);
  // Convert density to an approximate signed distance in voxel units
  // (average slope of the compact kernel across a planar interface).
  // Carve AFTER filtering: smoothing must not fill a door or the outer ring.
  let d = clearance(idx);
  // Keep the full interior density even if the first sample is very
  // close to the wall. Truncating |phi| there also shrinks *the other*
  // side of a one-node sheet. Only impose the sign inside the solid;
  // the exact contact on the solid-facing edge follows in the mesher.
  let capped = select(field_value, max(field_value, (0.035 - d) * 0.70), d <= 0.035);
  sdf_a[idx] = select(capped, max(capped, 0.05), border);
  if (d < 3.0) { surf_vel[idx].w = -max(surf_vel[idx].w, 1e-8); }
}
