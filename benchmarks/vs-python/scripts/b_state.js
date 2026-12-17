const b = D.materials.get('Magenta').node_tree.nodes.get('Principled BSDF');
return {object_count: D.objects.length, extra: D.objects.keys().filter(n => n.startsWith('Extra')).sort(),
  magenta_base_color: Array.from(b.inputs.get('Base Color').default_value).map(x => Math.round(x * 1000) / 1000),
  images: D.images.keys().sort(), filepath: D.filepath, is_dirty: D.is_dirty,
  spot0_x: Math.round(D.objects.get('Spot0').location.x * 1e4) / 1e4};