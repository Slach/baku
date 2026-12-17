import bpy
_m = bpy.data.materials["Magenta"]
_b = next(n for n in _m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
result = {"object_count": len(bpy.data.objects), "extra": sorted(o.name for o in bpy.data.objects if o.name.startswith("Extra")),
          "magenta_base_color": [round(x, 3) for x in _b.inputs["Base Color"].default_value],
          "images": sorted(i.name for i in bpy.data.images), "filepath": bpy.data.filepath, "is_dirty": bpy.data.is_dirty,
          "spot0_x": round(bpy.data.objects["Spot0"].location.x, 4)}
print("STATE", result)