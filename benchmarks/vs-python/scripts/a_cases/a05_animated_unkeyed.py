# A: Write an animated property without keying it, then change frame
import bpy
ob = bpy.data.objects["Anim"]
sc = bpy.context.scene
ob.location.z = 7.0
print("AFTER_WRITE location.z", ob.location.z, "frame", sc.frame_current)
sc.frame_set(2)
print("AFTER_FRAME_CHANGE location.z", ob.location.z, "frame", sc.frame_current)
