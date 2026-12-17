# A: Write a property that has a driver
import bpy
ob = bpy.data.objects["Driven"]
ob.location.y = 5.0
print("AFTER_WRITE location.y", ob.location.y)
bpy.context.view_layer.update()
print("AFTER_VIEW_LAYER_UPDATE location.y", ob.location.y)
bpy.context.scene.frame_set(bpy.context.scene.frame_current)
print("AFTER_FRAME_SET location.y", ob.location.y)
