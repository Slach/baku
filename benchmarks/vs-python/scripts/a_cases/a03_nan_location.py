# A: Set location.x to NaN
import bpy
ob = bpy.data.objects["Box"]
ob.location.x = float("nan")
print("AFTER_WRITE location.x", repr(ob.location.x))
bpy.context.view_layer.update()
print("AFTER_UPDATE matrix_world translation", [repr(v) for v in ob.matrix_world.translation])
