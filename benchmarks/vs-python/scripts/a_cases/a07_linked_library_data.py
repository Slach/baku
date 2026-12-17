# A: Write to an object linked from a library .blend
import bpy
ob = bpy.data.objects["LibProp"]
print("LIBRARY", ob.library.filepath if ob.library else None, "is_editable", ob.is_editable)
ob.location.x = 4.0
print("AFTER_WRITE location.x", ob.location.x)
