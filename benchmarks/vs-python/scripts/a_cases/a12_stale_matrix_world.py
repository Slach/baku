# A: Read matrix_world right after writing location (read trap, no depsgraph update)
import bpy
ob = bpy.data.objects["Box"]
ob.location = (3.0, 0.0, 0.0)
print("AFTER_WRITE location.x", ob.location.x, "matrix_world.translation.x", ob.matrix_world.translation.x)
bpy.context.view_layer.update()
print("AFTER_VIEW_LAYER_UPDATE matrix_world.translation.x", ob.matrix_world.translation.x)
