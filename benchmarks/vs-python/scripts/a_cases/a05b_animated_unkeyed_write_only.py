# A: Write an animated property without keying it (frame is changed by a later call)
import bpy
ob = bpy.data.objects["Anim"]
ob.location.z = 7.0
print("AFTER_WRITE location.z", ob.location.z, "frame", bpy.context.scene.frame_current)
