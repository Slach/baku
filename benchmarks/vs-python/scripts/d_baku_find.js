// D (Baku arm): one script that looks for all four kinds of defect scene-wide.
const lint = await ba.scene.lint({include_static: true, near_gap_mm: 5, top: 1000});
const meshes = D.objects.keys().filter(n => D.objects.get(n).type === 'MESH' && !D.objects.get(n).hide_render);
const proj = await ba.camera.project({objects: meshes, exact: true, occlusion: true});
return {
  lint_counts: {errors: lint.errors, warnings: lint.warnings, findings: lint.findings.length},
  near_gaps: lint.findings.filter(f => f.kind !== 'clipping').map(f => ({kind: f.kind, objects: f.objects, gap_mm: f.gap_mm, severity: f.severity})),
  crossings: lint.findings.filter(f => f.kind === 'clipping').map(f => ({objects: f.objects, depth_mm: f.depth_mm.max, motion: f.motion})),
  out_of_frame: proj.objects.filter(o => !o.in_frame).map(o => o.name),
  hidden: proj.objects.filter(o => o.in_frame && o.occlusion.unoccluded_fraction === 0).map(o => ({object: o.name, occluders: o.occlusion.occluders})),
};