// B: a script that fails halfway (Baku). params: {root, save?: bool, render?: bool}
for (let i = 0; i < 5; i++) {
  const ob = D.objects.new(`Extra${i}`, D.meshes.new(`Extra${i}`));
  C.scene.collection.objects.link(ob);
}

const bsdf = D.materials.get('Magenta').node_tree.nodes.get('Principled BSDF');
bsdf.inputs.get('Base Color').default_value = [0.0, 0.0, 1.0, 1.0];

const img = D.images.new('Tex', 64, 64);
await ba.image.save({image: img.name, path: params.root + '/tex.png'});

fs.write('notes.txt', 'overwritten by the failing script\n');

if (params.save) await ba.session.save({path: params.root + '/b_scene.blend'});
if (params.render) await ba.render.frame({path: params.root + '/b_render.png', preset: 'workbench', attach: 'none'});

throw new Error('deliberate failure after the edits');