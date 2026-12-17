import bpy
mat = bpy.data.materials["Mat"]
bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
s = bsdf.inputs["Roughness"]
p = s.bl_rna.properties["default_value"]
print("SOCKET", s.bl_idname, "hard", p.hard_min, p.hard_max, "soft", p.soft_min, p.soft_max, "subtype", p.subtype)
it = bsdf.interface if hasattr(bsdf, "interface") else None
s.default_value = -5.0
print("ROUGHNESS after -5:", s.default_value)
sc = bpy.context.scene
sc.cycles.samples = 0
print("cycles.samples after 0:", sc.cycles.samples)
sc.render.resolution_percentage = 0
print("resolution_percentage after 0:", sc.render.resolution_percentage)
ob = bpy.data.objects["Box"]
ob.location.x = float("inf")
print("location.x after inf:", ob.location.x)
try:
    ob.users = 3
except Exception as e:
    print("users write:", type(e).__name__, e)