// ba script crates/ba-fluid-gpu/examples/whitewater.js --params '{"shot":"espresso"}' --root "$PWD"
// Each recipe bakes a FLIP surface and a spray track. Load BOTH for playback.
// Distances in metres; the source clock is independent of the presentation fps.
const shot = params.shot ?? "espresso";
const emitters = [];
const colliders = [];

function source(shape, velocity = [0, 0, 0], phase = null, start = 0, end = 0) {
  emitters.push({
    id: `source${emitters.length}`, shape, initial_velocity: velocity,
    particles_per_cell: 4, jitter: 0.66, start_frame: start,
    ...(phase ? { phase } : {}),
    ...(end ? { continuous: true, end_frame: end } : {}),
  });
}

function jet(origin, direction, radius, start, end, phase) {
  source({ Jet: { origin, direction, radius } }, direction, phase, start, end);
}

// Finite overlapping tangent panels. Rigid keys rotate the box around its
// own centre. Leave the lip open; the bottom is the domain's closed Z face.
function glass(radius, height) {
  for (let i = 0; i < 40; i++) {
    const a = i * Math.PI / 20;
    const r = radius + 0.00143;
    const center = [r * Math.cos(a), r * Math.sin(a), height / 2 - 0.001];
    const half_extents = [0.0015, 0.00375, height / 2 + 0.001];
    colliders.push({
      id: `wall${i}`, shape: { Box: { center, half_extents } },
      keyframes: [{ frame: 0, rotation: [0, 0, Math.sin(a / 2), Math.cos(a / 2)] }],
      sticky: true, friction_override: 1.65, adhesion_override: 3.4,
    });
  }
}

function beer() {
  glass(0.0383, 0.148);
  // Two adjacent, stationary cylindrical fills, then a lighter incoming ale.
  source({ Jet: { origin: [0, 0, 0.001], direction: [0, 0, 1], radius: 0.036 } });
  source({ Jet: { origin: [0, 0, 0.073], direction: [0, 0, 1], radius: 0.035 } });
  jet([0.007, 0.0038, 0.187], [-0.105, 0.045, -1.46], 0.0078, 1, 70, {
    rest_density: 1006, viscosity: 0.0023, color: [1, 0.92, 0.61], absorption: [1.1, 12, 50],
  });
  return {
    resolution: [72, 72, 128], domain_max: [0.054, 0.054, 0.192], preroll: 24, fps: 122,
    rest_density: 1010, viscosity: 0.0027, mixing_rate: 0.45, flip_ratio: 0.25,
    whitewater: { enabled: true, max_particles: 320000, velocity_threshold: 1.86, radius_max_m: 0.00053 },
    foam: {
      nucleation_rate: 38, trapped_air_rate: 47, edge_affinity: 2.2, edge_shear_threshold: 0.16,
      crest_threshold: 0.12, clumping: 0.83, bubble_radius_mm: 0.51, dissolve_rate_s: 0.54,
      tint: [1, 0.966, 0.884],
    },
    optics: {
      base_color: [1, 0.87, 0.48, 1], absorption: [1.2, 15, 64], roughness: 0.032,
      transmission_weight: 0.992, volume_scatter_density: 0.42, foam_strength: 0.94,
      micro_ripple_strength: 0.012,
    },
  };
}

function espresso() {
  glass(0.0413, 0.067);
  const crema = {
    rest_density: 940, viscosity: 0.045, color: [0.64, 0.267, 0.055],
    absorption: [12, 36, 115], roughness: 0.21, transmission_weight: 0.065,
  };
  // Inscribe non-overlapping fills inside the circular collision proxy.
  for (let j = 0; j < 4; j++) {
    const x = (j - 2) * 0.018;
    const y = Math.sqrt(0.039 ** 2 - Math.max(x * x, (x + 0.018) ** 2));
    source({ Box: { min: [x, -y, 0.001], max: [x + 0.018, y, 0.035] } });
  }
  source({ Box: { min: [-0.028, -0.004, 0.036], max: [0.028, 0.022, 0.04] } },
    [-0.15, -0.018, 0], crema);
  // Switch the phase at the inlet. All subsequent transport is in the volume.
  const spout = [-0.0125, 0.005, 0.096];
  const velocity = [-0.065, -0.382, -0.96];
  jet(spout, velocity, 0.0044, 0, 6, crema);
  jet(spout, velocity, 0.0044, 7, 92);
  return {
    resolution: [72, 72, 72], domain_max: [0.054, 0.054, 0.108], preroll: 19, fps: 137,
    rest_density: 1005, viscosity: 0.002, mixing_rate: 0.23, flip_ratio: 0.51,
    whitewater: { enabled: true, max_particles: 190000, velocity_threshold: 1.86, radius_max_m: 0.00053 },
    foam: {
      trapped_air_rate: 26, edge_affinity: 0.4, edge_shear_threshold: 0.16,
      crest_threshold: 0.38, clumping: 0.83, bubble_radius_mm: 0.231, dissolve_rate_s: 0.54,
      tint: [0.88, 0.52, 0.19],
    },
    optics: {
      base_color: [0.084, 0.017, 0.003, 1], absorption: [65, 175, 300], roughness: 0.14,
      transmission_weight: 0.24, volume_scatter_density: 2, foam_strength: 0.12,
      micro_ripple_strength: 0.012,
    },
  };
}

function plunge() {
  source({ Box: { min: [-0.087, -0.116, 0.002], max: [0.232, 0.116, 0.081] } });
  source({ Box: { min: [-0.233, -0.116, 0.002], max: [-0.151, 0.116, 0.16] } });
  colliders.push({ shape: { Box: { center: [-0.119, 0, 0.039], half_extents: [0.028, 0.119, 0.037] } } });
  const fresh = { rest_density: 1000, viscosity: 0.001, absorption: [1.2, 0.51, 0.25], ior: 1.333 };
  jet([-0.114, 0.024, 0.308], [0.58, -0.27, -3.3], 0.02, 0, 62, fresh);
  jet([-0.137, -0.022, 0.308], [0.55, 0.11, -3.15], 0.016, 0, 55, fresh);
  return {
    resolution: [128, 64, 84], domain_max: [0.24, 0.12, 0.315], preroll: 9, fps: 142,
    rest_density: 1025, viscosity: 0.001, viscosity_iters: 2, mixing_rate: 0.36, flip_ratio: 0.62,
    whitewater: { enabled: true, max_particles: 350000, velocity_threshold: 2.05, radius_max_m: 0.0015 },
    foam: {
      trapped_air_rate: 123, edge_affinity: 0.25, edge_shear_threshold: 0.32,
      crest_threshold: 0.26, clumping: 0.77, bubble_radius_mm: 1.12, dissolve_rate_s: 1.8,
    },
    optics: { absorption: [3, 0.77, 0.39], foam_strength: 0.78, micro_ripple_strength: 0.072 },
  };
}

function marble() {
  const crimson = {
    preset: "blood", viscosity: 0.04, color: [0.24, 0.001, 0.006], absorption: [2, 70, 53],
    transmission_weight: 0.21, roughness: 0.076,
  };
  const honey = {
    preset: "honey", viscosity: 1.5, color: [1, 0.51, 0.11], absorption: [0.4, 3, 17],
    transmission_weight: 0.15, roughness: 0.082, shear_thinning_index: 1, yield_stress: 0,
  };
  const bands = [-0.157, -0.10, -0.074, -0.008, 0.021, 0.068, 0.157];
  [honey, crimson, honey, crimson, honey, null].forEach((phase, i) => {
    emitters.push({
      id: `band${i}`, phase, continuous: false, particles_per_cell: 3, jitter: 0.76,
      initial_velocity: [i % 2 ? -0.11 : 0.11, 0, 0],
      shape: { Box: {
        min: [-0.316, bands[i] + 0.0003, 0.002],
        max: [0.316, bands[i + 1] - 0.0003, 0.041],
      } },
    });
  });
  const keyframes = [];
  for (let frame = 1; frame <= 86; frame++) {
    const a = frame * 0.09;
    keyframes.push({ frame, translation: [0.133 * Math.sin(a), 0.088 * Math.cos(a), Math.max(0.042, 0.113 - frame * 0.006)] });
  }
  colliders.push({ id: "paddle", shape: { Sphere: { center: [0, 0, 0], radius: 0.035 } }, keyframes, sticky: true });
  return {
    frames: 72, preroll: 0, fps: 96, resolution: [160, 80, 48], domain_max: [0.32, 0.16, 0.192],
    surface_particles_per_cell: 5, flip_ratio: 0.49, viscosity_iters: 6, mixing_rate: 0.42,
    whitewater: { enabled: true, max_particles: 55000, velocity_threshold: 2 },
    foam: { trapped_air_rate: 18, bubble_radius_mm: 0.28, edge_affinity: 0.25 },
    optics: { foam_strength: 0, absorption: [1.9, 0.64, 0.38] }, output_object: "Ribbons",
  };
}

const recipes = { beer, espresso, plunge, marble };
if (!Object.hasOwn(recipes, shot)) throw Error("Choose beer, espresso, plunge or marble");
const config = recipes[shot]();
const [x, y] = config.domain_max;
return ba.fluid.solve({
  preset: "water", frames: 40, domain_min: [-x, -y, 0], emitters, colliders,
  narrow_band: true, max_particles: 1900000, surface_particles_per_cell: 6,
  meshing: { surface_scale: 2 }, viscosity_iters: 4, receivers: [], playback: "none",
  sequence_dir: params.cache ?? shot, output_object: "Flow", ...config,
});
