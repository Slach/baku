// The Baku mushroom as a vinyl toy: 37 objects, materials, three lights, a paper sweep and a
// 96-frame turntable, then a Cycles still. The README's pictures come from this file; goo.js pours the goo.
//
//   ba --session toy script examples/mushroom.js --root "$PWD" \
//     --params '{"out":"'"$PWD"'/hero.png","blend":"'"$PWD"'/mushroom.blend"}'
//   ba --session toy render.contact_sheet --json '{"path":"'"$PWD"'/sheet.png","views":[
//     {"label":"Hero","lens":85,"location":[0.9,-6.6,1.25],"target":[0,0,0.5]},
//     {"label":"Eye close-up","lens":110,"location":[0.3,-3.2,0.95],"target":[0,-0.5,0.72]}]}'
//
// params: out (PNG path), blend (optional .blend to save), samples (default 160), pct (render
// size in percent, default 100), key, fill, rim, world (light strengths).
await ba.session.reset({ width: 1600, height: 1000, fps: 24 });
const scene = C.scene;
const col = scene.collection;

function mat(name, rgb, o = {}) {
  const m = D.materials.new(name);
  m.use_nodes = true;
  const b = m.node_tree.nodes.get('Principled BSDF');
  b.inputs.get('Base Color').default_value = [rgb[0], rgb[1], rgb[2], 1];
  b.inputs.get('Roughness').default_value = o.rough ?? 0.28;
  b.inputs.get('Coat Weight').default_value = o.coat ?? 0.6;
  b.inputs.get('Coat Roughness').default_value = 0.08;
  if (o.sss) { b.inputs.get('Subsurface Weight').default_value = o.sss; }
  return m;
}
const M = {
  magenta: mat('Magenta', [0.79, 0.045, 0.42]),
  teal: mat('Teal', [0.045, 0.69, 0.53]),
  cream: mat('Cream', [0.905, 0.823, 0.679], { rough: 0.35 }),
  yellow: mat('Yellow', [1.0, 0.64, 0.014]),
  black: mat('Ink', [0.012, 0.008, 0.01], { rough: 0.2 }),
  white: mat('Glint', [1, 1, 1], { rough: 0.1 }),
  paper: mat('Paper', [0.905, 0.823, 0.679], { rough: 0.7, coat: 0 }),
};

function addMesh(name, verts, faces, material, subsurf = 2) {
  const me = D.meshes.new(name);
  me.from_pydata(verts, [], faces);
  me.update();
  me.shade_smooth();
  const ob = D.objects.new(name, me);
  col.objects.link(ob);
  me.materials.append(material);
  if (subsurf) { const s = ob.modifiers.new('Subsurf', 'SUBSURF'); s.levels = subsurf; s.render_levels = subsurf; }
  return ob;
}
function lathe(name, profile, material, seg = 32, subsurf = 2) {
  const verts = [], faces = [], n = profile.length;
  for (let i = 0; i < n; i++) for (let j = 0; j < seg; j++) {
    const a = 2 * Math.PI * j / seg;
    verts.push([profile[i][0] * Math.cos(a), profile[i][0] * Math.sin(a), profile[i][1]]);
  }
  for (let i = 0; i < n - 1; i++) for (let j = 0; j < seg; j++) {
    const k = (j + 1) % seg;
    faces.push([i * seg + j, i * seg + k, (i + 1) * seg + k, (i + 1) * seg + j]);
  }
  return addMesh(name, verts, faces, material, subsurf);
}
function ball(name, material, loc, scale, normal) {
  const p = [];
  for (let i = 0; i <= 12; i++) { const t = Math.PI * i / 12; p.push([Math.max(0.0005, Math.sin(t)), -Math.cos(t)]); }
  const ob = lathe(name, p, material, 24, 1);
  ob.location = loc; ob.scale = scale;
  if (normal) ob.rotation_euler = Vector(normal).to_track_quat('Z', 'Y').to_euler();
  return ob;
}

// Stem and cap
lathe('Stem', [[0.001, 0], [0.2, 0], [0.275, 0.03], [0.265, 0.1], [0.195, 0.26], [0.158, 0.45], [0.15, 0.6], [0.001, 0.6]], M.teal);
lathe('Cap', [[0.001, 0.57], [0.3, 0.56], [0.5, 0.5], [0.6, 0.465], [0.645, 0.5], [0.635, 0.585], [0.575, 0.745], [0.45, 0.9], [0.28, 1.0], [0.12, 1.045], [0.001, 1.055]], M.magenta, 48);

// A point on the dome and its normal (ellipsoid fit of the cap)
const DC = [0, 0, 0.5], DA = 0.64, DB = 0.555;
function dome(phiDeg, thetaDeg, lift = 0) {
  const f = phiDeg * Math.PI / 180, t = thetaDeg * Math.PI / 180;
  const n = [Math.sin(f) * Math.cos(t) / DA, Math.sin(f) * Math.sin(t) / DA, Math.cos(f) / DB];
  const l = Math.hypot(n[0], n[1], n[2]); n[0] /= l; n[1] /= l; n[2] /= l;
  const p = [DC[0] + DA * Math.sin(f) * Math.cos(t) + n[0] * lift, DC[1] + DA * Math.sin(f) * Math.sin(t) + n[1] * lift, DC[2] + DB * Math.cos(f) + n[2] * lift];
  return { p, n };
}

// Spots
const spots = [[24, -92, 0.075], [40, -142, 0.065], [42, -44, 0.07], [63, -152, 0.055], [61, -27, 0.055], [80, -133, 0.04], [81, -47, 0.042], [20, -15, 0.055], [17, -170, 0.05], [45, 5, 0.06], [48, 178, 0.06], [70, 8, 0.045], [72, 172, 0.045], [34, 60, 0.07], [30, 130, 0.065], [60, 95, 0.06], [8, 80, 0.05]];
spots.forEach(([f, t, r], i) => { const d = dome(f, t, 0.0); ball('Spot' + i, M.cream, d.p, [r, r * 0.88, r * 0.4], d.n); });

// Eye, facing the camera (-Y)
const eye = dome(64, -90);
const q = Vector(eye.n).to_track_quat('Z', 'Y');
function eyePart(name, material, sx, sy, sz, lift) {
  const d = dome(64, -90, lift);
  const ob = ball(name, material, d.p, [sx, sy, sz]);
  ob.rotation_euler = q.to_euler();
  return ob;
}
eyePart('EyeLid', M.black, 0.27, 0.165, 0.05, -0.014);
eyePart('EyeWhite', M.cream, 0.22, 0.12, 0.058, -0.002);
eyePart('Iris', M.yellow, 0.092, 0.092, 0.045, 0.03);
eyePart('Pupil', M.black, 0.047, 0.047, 0.034, 0.054);
const g = dome(64, -90, 0.069); ball('GlintDot', M.white, [g.p[0] + 0.022, g.p[1], g.p[2] + 0.026], [0.012, 0.012, 0.012]);

// Drips hanging from the rim
const drips = [[-128, 0.36, 1.25], [-104, 0.13, 0.8], [-58, 0.3, 1.1], [-30, 0.12, 0.75], [20, 0.26, 1.0], [150, 0.2, 0.9], [205, 0.3, 1.0]];
drips.forEach(([t, L, w], i) => {
  const a = t * Math.PI / 180, r = 0.058 * w;
  const ob = lathe('Drip' + i, [[0.001, -L], [r * 0.8, -L + r * 0.25], [r * 1.12, -L + r], [r * 0.95, -L + r * 2.4], [r * 0.7, -L * 0.4], [r * 0.78, 0], [r * 0.95, 0.05], [0.001, 0.07]], M.magenta, 20, 2);
  ob.location = [0.6 * Math.cos(a), 0.6 * Math.sin(a), 0.485];
});

// One pivot for the whole toy: 96 frames to a full turn, so the sequence loops
const pivot = D.objects.new('Toy', null); col.objects.link(pivot);
for (const ob of D.objects) if (ob !== pivot && ob.type === 'MESH') ob.parent = pivot;
pivot.animation_data_create(); pivot.animation_data.action = D.actions.new('Spin');
const fc = pivot.animation_data.action.fcurve_ensure_for_datablock(pivot, 'rotation_euler', { index: 2 });
fc.keyframe_points.add(2); fc.keyframe_points.foreach_set('co', [1, 0, 97, 2 * Math.PI]);
for (const k of fc.keyframe_points) k.interpolation = 'LINEAR';
fc.update(); scene.frame_start = 1; scene.frame_end = 96;

// Paper sweep
{
  const prof = [[-9, 0], [2.2, 0], [2.9, 0.08], [3.5, 0.45], [3.85, 1.05], [4, 2], [4, 9]];
  const verts = [], faces = [];
  prof.forEach(([y, z]) => { verts.push([-14, y, z]); verts.push([14, y, z]); });
  for (let i = 0; i < prof.length - 1; i++) faces.push([2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2]);
  const ob = addMesh('Sweep', verts, faces, M.paper, 0);
  const s = ob.modifiers.new('Subsurf', 'SUBSURF'); s.subdivision_type = 'SIMPLE'; s.levels = 1; s.render_levels = 1;
  const s2 = ob.modifiers.new('Smooth', 'SUBSURF'); s2.levels = 3; s2.render_levels = 3;
}

// Camera and lights
const aim = (ob, target) => { ob.rotation_euler = Vector(target).sub(ob.location).to_track_quat('-Z', 'Y').to_euler(); };
const cam = D.objects.new('Camera', D.cameras.new('Camera'));
col.objects.link(cam); cam.location = [0.9, -6.6, 1.25]; cam.data.lens = 85; aim(cam, [0, 0, 0.5]); scene.camera = cam;
cam.data.dof.use_dof = true; cam.data.dof.focus_distance = 6.1; cam.data.dof.aperture_fstop = 5.6;
function light(name, loc, energy, size, color = [1, 1, 1]) {
  const l = D.lights.new(name, 'AREA'); l.energy = energy; l.size = size; l.color = color;
  const ob = D.objects.new(name, l); col.objects.link(ob); ob.location = loc; aim(ob, [0, 0, 0.6]); return ob;
}
light('Key', [-2.6, -2.8, 3.6], params.key ?? 230, 2.6);
light('Fill', [3.2, -2.4, 1.2], params.fill ?? 24, 3, [1, 0.92, 0.85]);
light('Rim', [1.6, 2.4, 2.8], params.rim ?? 100, 1.2, [0.85, 1, 0.97]);
const world = D.worlds.new('World'); world.use_nodes = true; scene.world = world;
const bg = world.node_tree.nodes.get('Background');
bg.inputs.get('Color').default_value = [0.905, 0.823, 0.679, 1]; bg.inputs.get('Strength').default_value = params.world ?? 0.2;

scene.render.engine = 'CYCLES';
scene.cycles.samples = params.samples ?? 160; scene.cycles.use_denoising = true;
scene.view_settings.view_transform = 'Standard';
if (params.blend) await ba.session.save({ path: params.blend });
const still = await ba.render.frame({ path: params.out, attach: 'none', percentage: params.pct ?? 100 });
return { objects: D.objects.length, render_ms: still.render_ms };
