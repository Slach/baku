import bpy
_m = bpy.data.materials["Mat"]
_b = next(n for n in _m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
_box = bpy.data.objects.get("Box")
result = {
    "objects": sorted(o.name for o in bpy.data.objects),
    "base_color_default": [round(x, 4) for x in _b.inputs["Base Color"].default_value],
    "base_color_linked": _b.inputs["Base Color"].is_linked,
    "roughness": _b.inputs["Roughness"].default_value,
    "box_location": [repr(x) for x in _box.location] if _box else None,
    "box_idprops": list(_box.keys()) if _box else None,
    "driven_y": bpy.data.objects["Driven"].location.y,
    "anim_z": bpy.data.objects["Anim"].location.z,
    "frame": bpy.context.scene.frame_current,
    "libprop_x": bpy.data.objects["LibProp"].location.x,
    "subsurf_levels": _box.modifiers["Subsurf"].levels if _box else None,
    "box_v0_x": _box.data.vertices[0].co.x if _box else None,
    "mode": bpy.context.mode,
}
print("READBACK", result)