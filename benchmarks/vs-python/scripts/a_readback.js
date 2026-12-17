const m = D.materials.get('Mat');
const b = m.node_tree.nodes.get('Principled BSDF');
const box = D.objects.get('Box');
return {
  objects: D.objects.keys().sort(),
  base_color_default: Array.from(b.inputs.get('Base Color').default_value).map(x => Math.round(x * 1e4) / 1e4),
  base_color_linked: b.inputs.get('Base Color').is_linked,
  roughness: b.inputs.get('Roughness').default_value,
  box_location: box ? Array.from(box.location).map(String) : null,
  box_idprops: box ? box.keys() : null,
  driven_y: D.objects.get('Driven').location.y,
  anim_z: D.objects.get('Anim').location.z,
  frame: C.scene.frame_current,
  libprop_x: D.objects.get('LibProp').location.x,
  subsurf_levels: box ? box.modifiers.get('Subsurf').levels : null,
  box_v0_x: box ? box.data.vertices[0].co.x : null,
  mode: C.mode,
};