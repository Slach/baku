# A: Set default_value on a linked shader input
import bpy
mat = bpy.data.materials["Mat"]
bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
sock = bsdf.inputs["Base Color"]
sock.default_value = (1.0, 0.0, 0.0, 1.0)
print("AFTER_WRITE default_value", tuple(round(x, 4) for x in sock.default_value), "is_linked", sock.is_linked,
      "colour the shader actually uses (from the link)", tuple(round(x, 4) for x in sock.links[0].from_socket.default_value))
