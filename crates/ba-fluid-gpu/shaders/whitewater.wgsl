// V3: persistent ballistic secondary particles. The velocity kick is
// followed by the shared swept drift in collider_sdf.wgsl.

struct GpuSimParams {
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
  // Foam tuning: trapped_air_rate, crest_threshold, edge_affinity,
  // edge_shear_threshold.
  foam_a: vec4<f32>,
  // vorticity_threshold, clumping (0..1), dissolve_rate_s, bubble_radius_mm
  // (w == 0 disables the foam model and preserves legacy spray).
  foam_b: vec4<f32>,
};

struct GpuWhitewater {
  pos_life: vec4<f32>,
  vel_kind: vec4<f32>,
  extra_meta: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: GpuSimParams;
@group(0) @binding(1) var<storage, read_write> whitewater: array<GpuWhitewater>;
@group(0) @binding(2) var<storage, read> grid_vel: array<vec4<f32>>;
struct Primary {
  pos_mass: vec4<f32>, vel_vol: vec4<f32>, c0_wet: vec4<f32>, c1_age: vec4<f32>, c2_flags: vec4<f32>,
};
@group(0) @binding(3) var<storage, read> particles: array<Primary>;
@group(0) @binding(4) var<storage, read_write> counters: array<atomic<u32>>;

// G2P has consumed this substep's MAC deposits. Reuse one integer per
// pressure cell for a local population field, without a particle pair list.
@group(0) @binding(5) var<storage, read_write> population: array<atomic<u32>>;

@compute @workgroup_size(128)
fn clear_clusters(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
  let i = gid.x + gid.y*128u*ng.x;
  let d = params.grid_dims.xyz;
  if (i < d.x*d.y*d.z) { atomicStore(&population[i],0u); }
}
fn cluster_index(c: vec3<u32>) -> u32 {
  return c.x + params.grid_dims.x * (c.y + params.grid_dims.y*c.z);
}
@compute @workgroup_size(64)
fn deposit_clusters(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x >= u32(params.whitewater_cfg.w)) { return; }
  let w = whitewater[gid.x];
  if (w.pos_life.w <= 0.0 || w.vel_kind.w != 1.0) { return; }
  let g = (w.pos_life.xyz-params.domain_min_dx.xyz)*params.domain_max_inv_dx.w;
  let c = min(vec3<u32>(g),params.grid_dims.xyz-vec3<u32>(1u));
  atomicAdd(&population[cluster_index(c)],1u);
}
fn attraction(c: vec3<u32>, g: vec3<f32>) -> vec3<f32> {
  var moment = vec3<f32>(0.0);
  var total = 0.0;
  for (var i=0u; i<27u; i++) {
    let q = c + vec3<u32>(i%3u,(i/3u)%3u,i/9u) - vec3<u32>(1u);
    if (any(q>=params.grid_dims.xyz)) { continue; }
    let count = f32(atomicLoad(&population[cluster_index(q)])) - select(0.0,1.0,all(q==c));
    let offset = vec3<f32>(q)+vec3<f32>(0.5)-g;
    let weight = max(count,0.0)*max(0.0,1.0-0.25*dot(offset,offset));
    moment += weight*offset;
    total += weight;
  }
  return moment/max(1.0,total);
}

// Truncated n(r) proportional to r^-2. Drawing in inverse radius
// avoids piling an entire interval of the distribution at a clamp.
fn spectrum(u:f32,lo:f32,hi:f32)->f32 {
  return 1.0/mix(1.0/min(lo,hi),1.0/hi,u);
}

fn hash32(n: u32) -> u32 {
  var h = n;
  h = (h ^ (h >> 16u)) * 2146121005u;
  h = (h ^ (h >> 15u)) * 2221713035u;
  return h ^ (h >> 16u);
}

// Kick and retire before allocating any births. A tracked record remains in
// the same slot through spray -> entrained bubble -> surface foam transitions.
@compute @workgroup_size(64)
fn step_whitewater(@builtin(global_invocation_id) gid: vec3<u32>) {
  let slot = gid.x;
  if (slot >= u32(params.whitewater_cfg.w)) { return; }
  let dt = params.gravity_dt.w;
  let w = whitewater[slot];
  if (w.pos_life.w <= 0.0) { return; }
  let foam_enabled = params.foam_b.w > 0.0;
  let clump = clamp(params.foam_b.y, 0.0, 1.0);
  let old_kind = w.vel_kind.w;
  var lifetime = w.extra_meta.y;
  var life = w.pos_life.w - dt;
  var v = w.vel_kind.xyz;
  var kind = old_kind;
  var radius = w.extra_meta.x;
  let n = params.grid_dims.xyz;
  let g = (w.pos_life.xyz - params.domain_min_dx.xyz) * params.domain_max_inv_dx.w;
  let c = vec3<u32>(clamp(floor(g), vec3<f32>(0.0), vec3<f32>(n) - vec3<f32>(1.0)));
  let fx = n.x + 1u;
  let fxy = fx * (n.y + 1u);
  let f = c.x + c.y * fx + c.z * fxy;
  let grid = grid_vel[f];
  let mass = grid.w;
  let age = w.extra_meta.y - life;
  let dx = params.domain_min_dx.w;
  let max_r = max(1e-5, min(0.14 * dx, max(params.extra.y, params.witness_max.w)));
  let foam_life = clamp(1.0 / max(params.foam_b.z, 1e-5), 0.05, 30.0);
  if (foam_enabled) {
    if (kind == 0.0 && mass > 0.68 && age > 0.04) {
      // Re-entry after a short separation interval. Dissolve most impacts;
      // turbulent entrainment leaves a short-lived buoyant population.
      if (hash32(slot) % 5u == 0u) {
        kind = 2.0;
        radius = spectrum(f32(hash32(slot+11u)&65535u)/65536.0, 0.15*max_r,max_r);
      } else {
        life = 0.0;
      }
    } else if (kind == 2.0 && mass < 0.48) {
      // Bubble reaches the free surface and becomes surface foam.
      kind = 1.0;
      // Whitewater lifetime is a hard upper bound for every kind.
      if (foam_life < life) {
        life = foam_life;
        lifetime = age + life;
      }
      radius = min(max_r, radius * (1.0 + 0.35 * clump));
    } else if (kind == 1.0 && mass < 0.12) {
      kind = 0.0;
      radius *= 0.68;
    }
    if (kind == 1.0 && mass > 0.93) { kind = 2.0; }
  } else if (mass > 0.68 && age > 0.04) {
    life = 0.0;
  }
  if (life <= 0.0) {
    whitewater[slot].pos_life.w = 0.0;
    return;
  }
  if (kind == 0.0) {
    // Quadratic sphere drag in the wind frame. The implicit denominator
    // prevents reversal at high speed or very small radii.
    let wind = params.force_field.xyz;
    let relative = v + dt * params.gravity_dt.xyz - wind;
    let k = 1.2 * params.whitewater_cfg.z / (params.fluid_phys.x * max(radius, 1e-5));
    v = wind + relative / (1.0 + k * dt * length(relative));
  } else {
    let flow = 0.5 * (grid.xyz + vec3<f32>(grid_vel[f + 1u].x, grid_vel[f + fx].y, grid_vel[f + fxy].z));
    let gravity = params.gravity_dt.xyz;
    var rise = 0.0;
    if (foam_enabled && kind == 2.0) {
      // Physical rise speed from Stokes drag at low radius and inertial
      // drag at larger radius, bounded for numerical stability.
      let gmag = max(length(gravity), 1e-6);
      let rho = max(params.fluid_phys.x, 1e-3);
      let mu = max(params.fluid_phys.z, 1e-6);
      let r = max(radius, 1e-5);
      let stokes = (2.0 / 9.0) * rho * gmag * r * r / mu;
      let buoyancy = max(0.0, 1.0 - 1.2 / rho);
      let inertial = sqrt((16.0 / 3.0) * buoyancy * gmag * r);
      let terminal = 1.0 / (1.0 / max(stokes, 1e-4) + 1.0 / max(inertial, 1e-4));
      rise = clamp(terminal, 0.005, 0.5);
    }
    let up = -gravity/max(length(gravity),1e-6);
    var drift = rise*up;
    if (kind == 1.0 && clump > 0.0) {
      let cohesion = attraction(c,g);
      drift += 12.0*dx*clump*(cohesion-up*dot(cohesion,up));
    }
    v = mix(v, flow + drift, 1.0 - exp(-32.0 * dt));
  }
  whitewater[slot].pos_life.w = life;
  whitewater[slot].vel_kind = vec4<f32>(v, kind);
  if (foam_enabled) {
    whitewater[slot].extra_meta = vec4<f32>(radius, lifetime, w.extra_meta.z, w.extra_meta.w);
  }
}

// Deterministic 64-slot free lists. A ballot using portable shared words
// (no subgroup-size assumptions) matches each request rank to a dead slot.
// A full block never overwrites survivors or contends on a global allocator.
var<workgroup> vacancies: array<atomic<u32>, 2>;
var<workgroup> requests: array<atomic<u32>, 2>;
fn nth_set(bits: u32, n: u32) -> u32 {
  var mask = bits;
  for (var i = 0u; i < n; i++) { mask &= mask - 1u; }
  return firstTrailingBit(mask);
}

@compute @workgroup_size(64)
fn spawn_whitewater(@builtin(global_invocation_id) gid: vec3<u32>,
                    @builtin(local_invocation_index) lane: u32,
                    @builtin(num_workgroups) groups: vec3<u32>) {
  let cap = u32(params.whitewater_cfg.w);
  let word = lane / 32u;
  let bit = 1u << (lane & 31u);
  if (gid.x < cap && whitewater[gid.x].pos_life.w <= 0.0) { atomicOr(&vacancies[word], bit); }
  workgroupBarrier();
  let free0 = atomicLoad(&vacancies[0]);
  let free1 = atomicLoad(&vacancies[1]);
  let available = countOneBits(free0) + countOneBits(free1);
  let count = params.grid_dims.w;
  let tick = hash32(params.bounds_flags.z * 2891336453u + (params.bounds_flags.y & 65535u) * 277803737u);
  var used = 0u;
  for (var start = 0u; start < count; start += groups.x * 64u) {
    if (lane < 2u) { atomicStore(&requests[lane], 0u); }
    workgroupBarrier();
    let i = start + gid.x;
    let pid = (i + tick % count) % count;
    let wants = i < count && (bitcast<u32>(particles[pid].c2_flags.w) & 5u) == 5u;
    if (wants) { atomicOr(&requests[word], bit); }
    workgroupBarrier();
    let lo = atomicLoad(&requests[0]);
    let hi = atomicLoad(&requests[1]);
    let rank = used + select(countOneBits(lo & (bit - 1u)), countOneBits(lo) + countOneBits(hi & (bit - 1u)), word == 1u);
    if (wants && rank < available) {
      var slot = gid.x - lane;
      if (rank < countOneBits(free0)) { slot += nth_set(free0, rank); }
      else { slot += 32u + nth_set(free1, rank - countOneBits(free0)); }
      let p = particles[pid];
      let seed = hash32(pid ^ tick ^ 426917u);
      let rand = vec3<f32>(f32(seed & 255u), f32((seed >> 8u) & 255u), f32((seed >> 16u) & 255u)) / 255.0;
      let size = f32(hash32(seed+789u)&65535u)/65536.0;
      // At high strain bias the spectrum towards finer beads. Use the
      // same local strain Weber number as G2P, not absolute jet speed.
      let dx = params.domain_min_dx.w;
      let strain2 = dot(p.c0_wet.xyz, p.c0_wet.xyz) + dot(p.c1_age.xyz, p.c1_age.xyz)
                  + dot(p.c2_flags.xyz, p.c2_flags.xyz);
      let we = params.fluid_phys.x * dx * dx * dx * strain2 / (16.0 * max(1e-6, params.fluid_phys.w));
      let fine = mix(size,sqrt(size)*size,smoothstep(12.0,80.0,we));
      let speed = length(p.vel_vol.xyz);
      let max_r = max(1e-5,min(0.14*dx,params.witness_max.w));
      var radius = spectrum(fine, params.extra.y,max_r);
      var lifetime = params.extra.w;
      var kind = 0.0;
      if (params.foam_b.w > 0.0) {
        let flags = bitcast<u32>(p.c2_flags.w);
        let kind_bits = (flags >> 19u) & 3u;
        let edge_spawn = (flags & (1u << 21u)) != 0u;
        let bubble_r = clamp(params.foam_b.w*0.001,1e-5,max_r);
        kind = 0.0;
        if (kind_bits == 1u) { kind = 1.0; } else if (kind_bits == 2u) { kind = 2.0; }
        if (kind == 2.0) {
          radius = spectrum(size,0.22*bubble_r,bubble_r);
          lifetime = max(params.extra.w, params.gravity_dt.w);
        } else if (kind == 1.0) {
          let foam_life = clamp(1.0 / max(params.foam_b.z, 1e-5), 0.05, 30.0);
          let edge_gain = select(1.0, 1.0 + 0.25 * params.foam_b.y, edge_spawn);
          let calm_gain = select(1.0, 1.25, edge_spawn && speed < max(params.foam_a.w, 0.0));
          lifetime = min(params.extra.w, foam_life * edge_gain * calm_gain);
          radius = spectrum(size,0.17*bubble_r,bubble_r);
        }
      }
      let vel = p.vel_vol.xyz + (rand - vec3<f32>(0.5)) * (select(0.08,0.35,kind==0.0) * speed);
      // Birth at the pre-drift parent inside its collision skin. Newborn
      // and parent then receive exactly one swept drift.
      whitewater[slot] = GpuWhitewater(
        vec4<f32>(p.pos_mass.xyz, max(0.0, lifetime - params.gravity_dt.w)),
        vec4<f32>(vel, kind),
        vec4<f32>(radius, lifetime, params.extra.x, f32(slot)));
    }
    used += countOneBits(lo) + countOneBits(hi);
    workgroupBarrier();
  }
  if (lane == 0u && used > available) {
    atomicAdd(&counters[0], used - available);
    atomicOr(&counters[5], 2u);
  }
}
