// A: Set Principled Roughness to 99
const sock = D.materials.get('Mat').node_tree.nodes.get('Principled BSDF').inputs.get('Roughness');
sock.default_value = 99.0;
return {after_write: sock.default_value};
