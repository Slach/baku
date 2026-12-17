# A: Assign to a misspelt property (ob.locaton)
import bpy
ob = bpy.data.objects["Box"]
ob.locaton = (1.0, 2.0, 3.0)
print("AFTER_WRITE location", tuple(ob.location))
