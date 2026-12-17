import bpy, sys
# Heavier scene: +1 subdivision level (viewport and render) on every Subsurf modifier of the toy's parts.
for ob in bpy.data.objects:
    if ob.parent and ob.parent.name == 'Toy':
        for m in ob.modifiers:
            if m.type == 'SUBSURF':
                m.levels += 1
                m.render_levels += 1
def tris(mode):
    dg = bpy.context.evaluated_depsgraph_get()
    n = 0
    for ob in bpy.context.scene.objects:
        if ob.type == 'MESH':
            eo = ob.evaluated_get(dg); me = eo.to_mesh(); me.calc_loop_triangles(); n += len(me.loop_triangles); eo.to_mesh_clear()
    return n
print("HEAVY viewport-evaluated triangles", tris('VIEWPORT'))
print("LEVELS", sorted({(m.levels, m.render_levels) for ob in bpy.data.objects for m in ob.modifiers if m.type == 'SUBSURF'}))
bpy.ops.wm.save_as_mainfile(filepath=sys.argv[sys.argv.index('--') + 1])