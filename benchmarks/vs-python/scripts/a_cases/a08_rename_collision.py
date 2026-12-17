# A: Rename an object to a name that is already taken
import bpy
ob = bpy.data.objects["Box"]
ob.name = "Target"
print("AFTER_WRITE name", repr(ob.name), "objects", sorted(o.name for o in bpy.data.objects))
