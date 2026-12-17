# A: Write mesh vertices through ob.data while the object is in Edit Mode
import bpy
ob = bpy.data.objects["Box"]
bpy.context.view_layer.objects.active = ob
bpy.ops.object.mode_set(mode="EDIT")
before = ob.data.vertices[0].co.x
ob.data.vertices[0].co.x = 5.0
print("AFTER_WRITE v0.x", ob.data.vertices[0].co.x, "(was", before, ") mode", bpy.context.mode)
bpy.ops.object.mode_set(mode="OBJECT")
print("AFTER_LEAVING_EDIT_MODE v0.x", ob.data.vertices[0].co.x)
