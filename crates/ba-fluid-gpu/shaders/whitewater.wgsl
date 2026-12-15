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
  var life = w.pos_life.w - dt;
  var v = w.vel_kind.xyz;
  var kind = w.vel_kind.w;
  let n = params.grid_dims.xyz;
  let g = (w.pos_life.xyz - params.domain_min_dx.xyz) * params.domain_max_inv_dx.w;
  let c = vec3<u32>(clamp(floor(g), vec3<f32>(0.0), vec3<f32>(n) - vec3<f32>(1.0)));
  let fx = n.x + 1u;
  let fxy = fx * (n.y + 1u);
  let f = c.x + c.y * fx + c.z * fxy;
  let grid = grid_vel[f];
  let mass = grid.w;
  let age = w.extra_meta.y - life;
  if (kind == 0.0 && mass > 0.68 && age > 0.04) {
    // Re-entry after a short separation interval. Dissolve most impacts;
    // turbulent entrainment leaves a short-lived buoyant population.
    if (hash32(slot) % 5u == 0u) { kind = 2.0; } else { life = 0.0; }
  } else if (kind == 2.0 && mass < 0.48) {
    kind = 1.0;
  } else if (kind == 1.0 && mass < 0.12) {
    kind = 0.0;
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
    let k = 1.2 * params.whitewater_cfg.z / (params.fluid_phys.x * max(w.extra_meta.x, 1e-5));
    v = wind + relative / (1.0 + k * dt * length(relative));
  } else {
    let flow = 0.5 * (grid.xyz + vec3<f32>(grid_vel[f + 1u].x, grid_vel[f + fx].y, grid_vel[f + fxy].z));
    let gravity = params.gravity_dt.xyz;
    let rise = select(0.0, 0.25, kind == 2.0);
    v = mix(v, flow - rise * gravity / max(length(gravity), 1e-6), 1.0 - exp(-18.0 * dt));
  }
  whitewater[slot].pos_life.w = life;
  whitewater[slot].vel_kind = vec4<f32>(v, kind);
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
      let size = f32(seed >> 24u) / 255.0;
      // At high strain bias the spectrum towards finer beads. Use the
      // same local strain Weber number as G2P, not absolute jet speed.
      let dx = params.domain_min_dx.w;
      let strain2 = dot(p.c0_wet.xyz, p.c0_wet.xyz) + dot(p.c1_age.xyz, p.c1_age.xyz)
                  + dot(p.c2_flags.xyz, p.c2_flags.xyz);
      let we = params.fluid_phys.x * dx * dx * dx * strain2 / (16.0 * max(1e-6, params.fluid_phys.w));
      let spectrum = size * size * size * mix(1.0, size, smoothstep(12.0, 80.0, we));
      let radius = min(0.14 * dx, mix(params.extra.y, params.witness_max.w, spectrum));
      let foam = p.c0_wet.w > 0.15 && length(p.vel_vol.xyz) < 1.45 * params.whitewater_cfg.x;
      let lifetime = params.extra.w;
      let vel = p.vel_vol.xyz + (rand - vec3<f32>(0.5)) * (0.35 * length(p.vel_vol.xyz));
      // Birth at the pre-drift parent inside its collision skin. Newborn
      // and parent then receive exactly one swept drift.
      whitewater[slot] = GpuWhitewater(
        vec4<f32>(p.pos_mass.xyz, max(0.0, lifetime - params.gravity_dt.w)),
        vec4<f32>(vel, select(0.0, 1.0, foam)),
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
