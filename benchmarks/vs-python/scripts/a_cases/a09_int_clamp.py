# A: Set Subsurf levels to 50 (integer hard limit)
import bpy
mod = bpy.data.objects["Box"].modifiers["Subsurf"]
mod.levels = 50
print("AFTER_WRITE levels", mod.levels)
