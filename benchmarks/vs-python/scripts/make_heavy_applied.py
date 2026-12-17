"""Variant of the heavier scene whose triangles are real mesh data (Subsurf applied), so the .blend itself is heavy.
    blender -b heavy.blend --python-exit-code 1 --python make_heavy_applied.py -- OUT.blend"""
import bpy, sys
dg = bpy.context.evaluated_depsgraph_get()
n = 0
for ob in list(bpy.context.scene.objects):
    if ob.type == "MESH" and ob.modifiers:
        me = bpy.data.meshes.new_from_object(ob.evaluated_get(dg))
        me.name = ob.data.name + "_applied"
        old = ob.data
        ob.modifiers.clear()
        ob.data = me
        bpy.data.meshes.remove(old)
    if ob.type == "MESH":
        ob.data.calc_loop_triangles()
        n += len(ob.data.loop_triangles)
print("APPLIED base-mesh triangles", n)
bpy.ops.wm.save_as_mainfile(filepath=sys.argv[sys.argv.index("--") + 1])