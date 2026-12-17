# A: Set Principled Roughness to 99
import bpy
mat = bpy.data.materials["Mat"]
bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
sock = bsdf.inputs["Roughness"]
sock.default_value = 99.0
print("AFTER_WRITE roughness", sock.default_value)
