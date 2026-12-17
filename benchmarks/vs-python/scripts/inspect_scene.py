import bpy, sys, json
print("VERSION", bpy.app.version_string, "file saved by", bpy.data.version, "filepath", bpy.data.filepath)
sc = bpy.context.scene
dg = bpy.context.evaluated_depsgraph_get()
tris = 0
rows = []
for ob in sc.objects:
    t = 0
    if ob.type == 'MESH':
        eo = ob.evaluated_get(dg)
        me = eo.to_mesh()
        me.calc_loop_triangles()
        t = len(me.loop_triangles)
        eo.to_mesh_clear()
    tris += t
    rows.append((ob.name, ob.type, t, [round(v, 4) for v in ob.matrix_world.translation], [m.type for m in ob.modifiers], ob.parent.name if ob.parent else None, ob.hide_render))
for r in rows: print("OBJ", json.dumps(r))
print("COUNT objects", len(sc.objects), "tris", tris)
print("ENGINE", sc.render.engine, "res", sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage, "samples", sc.cycles.samples, "device", sc.cycles.device, "camera", sc.camera.name if sc.camera else None)
print("FRAME", sc.frame_current, sc.frame_start, sc.frame_end)
cp = bpy.context.preferences.addons['cycles'].preferences
print("PREFS compute_device_type", cp.compute_device_type)
cp.refresh_devices()
for d in cp.devices: print("DEV", d.name, d.type, d.use)
print("IMAGES", [(i.name, i.filepath, i.packed_file is not None) for i in bpy.data.images])
print("LIBS", [l.filepath for l in bpy.data.libraries])
print("ACTIONS", [a.name for a in bpy.data.actions])