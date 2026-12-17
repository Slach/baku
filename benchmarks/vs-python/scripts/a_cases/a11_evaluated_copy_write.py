# A: Write to the evaluated copy of an object instead of the original
import bpy
ob = bpy.data.objects["Box"]
dg = bpy.context.evaluated_depsgraph_get()
ev = ob.evaluated_get(dg)
ev.location.x = 9.0
print("AFTER_WRITE evaluated.location.x", ev.location.x, "original.location.x", ob.location.x)
ob.location.y = 0.25
bpy.context.view_layer.update()
print("AFTER_NEXT_EVALUATION evaluated.location.x", ob.evaluated_get(dg).location.x, "original.location.x", ob.location.x)
