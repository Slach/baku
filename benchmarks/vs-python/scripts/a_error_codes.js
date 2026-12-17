// A: what a script sees when it catches each refused write (error name, code and other fields).
function probe(label, f) {
  try { f(); return {label, threw: false}; }
  catch (e) {
    const own = {};
    for (const k of Object.getOwnPropertyNames(e)) if (k !== 'stack') own[k] = String(e[k]);
    return {label, threw: true, name: e.name, code: e.code === undefined ? null : e.code, own};
  }
}
const bsdf = D.materials.get('Mat').node_tree.nodes.get('Principled BSDF');
return [
  probe('linked socket', () => { bsdf.inputs.get('Base Color').default_value = [1, 0, 0, 1]; }),
  probe('roughness 99', () => { bsdf.inputs.get('Roughness').default_value = 99; }),
  probe('roughness -5', () => { bsdf.inputs.get('Roughness').default_value = -5; }),
  probe('NaN location', () => { D.objects.get('Box').location.x = NaN; }),
  probe('Infinity location', () => { D.objects.get('Box').location.x = Infinity; }),
  probe('driven', () => { D.objects.get('Driven').location.y = 5; }),
  probe('typo', () => { D.objects.get('Box').locaton = [1, 2, 3]; }),
  probe('library data', () => { D.objects.get('LibProp').location.x = 4; }),
  probe('subsurf levels 50', () => { D.objects.get('Box').modifiers.get('Subsurf').levels = 50; }),
  probe('read-only property', () => { D.objects.get('Box').users = 3; }),
  probe('cycles samples 0', () => { C.scene.cycles.samples = 0; }),
  probe('render percentage 0', () => { C.scene.render.resolution_percentage = 0; }),
];