// goo.js: thick yellow goo poured on the Baku mushroom cap (Baku 0.7.4, Psychoscript).
//
// Run from the work directory (W) that holds mushroom.blend:
//   ba --session goo script goo.js --root W --timeout_ms 1800000 --params '{"W":"<abs W>", ...}'
//
// Modes (combine as needed, they run in this order):
//   prepare:true   open W/mushroom.blend, remove the Toy spin, save W/goo.blend (light scene, no fluid)
//   open:"goo.blend"  open an existing scene first
//   solve:true     GPU fluid solve into W/<take> and key it into the scene (collection FluidGPU)
//   import:true    instead of solving, key an existing cache W/<take> into the scene
//   despeckle:N    hide mesh islands under N vertices (the solver meshes stray particles as 42-vertex balls)
//   stills:[f..]   workbench stills W/<take>_wb_<frame>.png
//   cycles:[f..]   Cycles preview stills W/<take>_c<frame>.png (960x600, 48 samples)
//   sequence:{out_dir,mp4,width,height,samples,frame_start,frame_end}  final Cycles sequence
//   still:{frame,path,width,height,samples}                            final hero still
// The defaults below are the delivered take (take04).
const p = params;
const W = p.W;
const out = {};

if (p.prepare) {
  await ba.session.open({ path: W + '/mushroom.blend' });
  const toy = D.objects.get('Toy');
  if (toy.animation_data) toy.animation_data_clear();
  toy.rotation_euler = [0, 0, 0];
  C.scene.frame_start = 1; C.scene.frame_end = 120; C.scene.frame_set(1);
  C.scene.render.resolution_x = 1280; C.scene.render.resolution_y = 800;
  await ba.session.save({ path: W + '/goo.blend' });
}
if (p.open) await ba.session.open({ path: W + '/' + p.open });

function worldMesh(name) {
  const ob = D.objects.get(name);
  const m = bulk.mesh_read({ object: name, normals: false });
  const mw = ob.matrix_world;
  const P = m.positions, vertices = [];
  for (let i = 0; i < P.length; i += 3) {
    const v = mw.matmul(Vector([P[i], P[i + 1], P[i + 2]]));
    vertices.push([v.x, v.y, v.z]);
  }
  const triangles = [];
  let c = 0;
  for (let f = 0; f < m.face_sizes.length; f++) {
    const n = m.face_sizes[f];
    for (let k = 1; k < n - 1; k++) triangles.push([m.face_vertices[c], m.face_vertices[c + k], m.face_vertices[c + k + 1]]);
    c += n;
  }
  return { vertices, triangles };
}

// Opaque glossy "liquid vinyl" material, in the toy's own yellow
let goo = D.materials.get('Goo');
if (!goo) { goo = D.materials.new('Goo'); goo.use_nodes = true; }
{
  const b = goo.node_tree.nodes.get('Principled BSDF');
  const col = p.color ?? [1.0, 0.64, 0.014];
  b.inputs.get('Base Color').default_value = [col[0], col[1], col[2], 1];
  b.inputs.get('Roughness').default_value = p.rough ?? 0.16;
  b.inputs.get('Coat Weight').default_value = 1.0;
  b.inputs.get('Coat Roughness').default_value = 0.04;
}

const take = p.take ?? 'take04';

if (p.solve) {
  // Every visible solid of the toy is a collider: cap and spots are sticky, the eye and stem are not.
  const dryNames = ['Stem', 'EyeLid', 'EyeWhite', 'Iris', 'Pupil'];
  const names = ['Cap', ...dryNames, ...D.objects.keys().filter(n => n.startsWith('Spot'))];
  const colliders = names.map(n => ({ id: n, sticky: !dryNames.includes(n), shape: { TriangleMesh: worldMesh(n) } }));
  colliders.push({ id: 'Floor', sticky: true, shape: { Plane: { normal: [0, 0, 1], offset: 0 } } });

  const vox = (p.voxel_mm ?? 12.5) / 1000;
  const dmin = p.domain_min ?? [-0.96, -0.96, 0], dmax = p.domain_max ?? [0.96, 0.96, 1.52];
  const resolution = [0, 1, 2].map(i => Math.round((dmax[i] - dmin[i]) / vox));
  const cfg = {
    preset: p.preset ?? 'honey',
    viscosity: 8, yield_stress: 35,   // Pa·s, Pa: slow, and a coat stays on the dome
    v6: true, lip_inlet: true,        // continuous column; without v6 the jet is a stack of per-frame pucks
    receivers: [],                    // no wetting layer: it reads as blotches in an opaque material
    whitewater: false, foam: false,
    resolution, domain_min: dmin, domain_max: dmax,
    fps: 24, frames: p.frames ?? 120,
    max_particles: p.max_particles ?? 4000000,
    boundaries: { x_min_closed: false, x_max_closed: false, y_min_closed: false, y_max_closed: false, z_min_closed: true, z_max_closed: false },
    emitters: [{
      id: 'pour', continuous: true, start_frame: p.pour_start ?? 6, end_frame: p.pour_end ?? 42, particles_per_cell: 8,
      // just above the frame, 4 cm behind the apex so less goo runs over the eye
      shape: { Jet: { origin: p.origin ?? [0, 0.04, 1.42], direction: [0, 0, -1], radius: p.radius ?? 0.075 } },
      initial_velocity: [0, 0, -(p.speed ?? 2.2)],
    }],
    colliders,
    sequence_dir: take,
    output_object: 'FluidGPU',
    materials: { liquid: 'Goo' },
    ...(p.recipe ?? {}),
  };
  const t0 = Date.now();
  const r = await ba.fluid.solve(cfg);
  const g = r.gpu_fluid ?? {};
  out.solve = { wall_ms: Date.now() - t0, resolution, elapsed_ms: r.elapsed_ms, voxel_mm: g.voxel_mm, surface_mm: g.surface_mm, avg_frame_ms: g.avg_frame_ms, avg_step_ms: g.avg_step_ms, liquid: g.liquid, mesh: g.mesh, layers: g.layers, warnings: g.warnings };
} else if (p.import) {
  const r = await ba.fluid.import_sequence({ sequence_dir: take, output_object: 'FluidGPU', materials: { liquid: 'Goo' } });
  out.import = { elapsed_ms: r.elapsed_ms, objects: (r.baked?.[0]?.objects ?? []).length, keys: Object.keys(r) };
}

if (p.despeckle) {
  let ng = D.node_groups.get('GooDespeckle');
  if (ng) D.node_groups.remove(ng);
  ng = D.node_groups.new('GooDespeckle', 'GeometryNodeTree');
  ng.interface.new_socket('Geometry', { in_out: 'INPUT', socket_type: 'NodeSocketGeometry' });
  ng.interface.new_socket('Geometry', { in_out: 'OUTPUT', socket_type: 'NodeSocketGeometry' });
  const N = ng.nodes, L = ng.links;
  const inp = N.new('NodeGroupInput'), outp = N.new('NodeGroupOutput');
  const isl = N.new('GeometryNodeInputMeshIsland');
  const acc = N.new('GeometryNodeAccumulateField'); acc.data_type = 'INT'; acc.domain = 'POINT';
  const cmp = N.new('FunctionNodeCompare'); cmp.data_type = 'INT'; cmp.operation = 'LESS_THAN';
  const del = N.new('GeometryNodeDeleteGeometry'); del.domain = 'POINT';
  const en = (sockets, name) => { for (const s of sockets) if (s.name === name && s.enabled) return s; throw new Error('no socket ' + name); };
  en(acc.inputs, 'Value').default_value = 1;
  L.new(isl.outputs.get('Island Index'), en(acc.inputs, 'Group ID'));
  L.new(en(acc.outputs, 'Total'), en(cmp.inputs, 'A'));
  en(cmp.inputs, 'B').default_value = p.despeckle;
  L.new(en(cmp.outputs, 'Result'), en(del.inputs, 'Selection'));
  L.new(inp.outputs[0], en(del.inputs, 'Geometry'));
  L.new(en(del.outputs, 'Geometry'), outp.inputs[0]);
  let n = 0;
  for (const ob of D.objects) {
    if (!ob.name.startsWith('FluidGPU.liquid.')) continue;
    const m = ob.modifiers.get('Despeckle') ?? ob.modifiers.new('Despeckle', 'NODES');
    m.node_group = ng; n++;
  }
  out.despeckled = n;
}

const pad = (f) => String(f).padStart(4, '0');
for (const f of (p.stills ?? [])) await ba.render.frame({ frame: f, path: `${W}/${take}_wb_${pad(f)}.png`, preset: 'workbench', width: 960, height: 600, attach: 'none' });
for (const f of (p.cycles ?? [])) await ba.render.frame({ frame: f, path: `${W}/${take}_c${pad(f)}.png`, width: 960, height: 600, samples: 48, attach: 'none' });

if (p.sequence) {
  const s = p.sequence;
  const r = await ba.render.sequence({ out_dir: s.out_dir ?? W + '/frames', encode_mp4: s.mp4 ?? W + '/goo.mp4', fps: 24, frame_start: s.frame_start ?? 1, frame_end: s.frame_end ?? 120, width: s.width ?? 1280, height: s.height ?? 800, samples: s.samples ?? 128 });
  out.sequence = { elapsed_ms: r.elapsed_ms, frames_rendered: r.frames_rendered, first_frame_ms: r.first_frame_ms, steady_frame_ms: r.steady_frame_ms, kernel_compile_ms: r.kernel_compile_ms, device: r.device, engine: r.engine, samples: r.samples, resolution: r.resolution, video_path: r.video_path, blank_frames: r.blank_frames, warnings: r.warnings, degraded_warnings: r.degraded_warnings };
}
if (p.still) {
  const s = p.still;
  const r = await ba.render.frame({ frame: s.frame, path: s.path ?? W + '/goo_still.png', width: s.width ?? 1600, height: s.height ?? 1000, samples: s.samples ?? 200, attach: 'none' });
  out.still = { render_ms: r.render_ms, elapsed_ms: r.elapsed_ms, samples: r.samples, width: r.width, height: r.height, stats: r.stats, warnings: r.warnings };
}
return out;