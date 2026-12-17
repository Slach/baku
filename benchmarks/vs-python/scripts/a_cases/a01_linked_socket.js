// A: Set default_value on a linked shader input
const sock = D.materials.get('Mat').node_tree.nodes.get('Principled BSDF').inputs.get('Base Color');
sock.default_value = [1.0, 0.0, 0.0, 1.0];
return {after_write: Array.from(sock.default_value), is_linked: sock.is_linked};
