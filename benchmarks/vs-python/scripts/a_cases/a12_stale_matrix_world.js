// A: Read matrix_world right after writing location (read trap, no depsgraph update)
const ob = D.objects.get('Box');
ob.location = [3.0, 0.0, 0.0];
const after_write = {location_x: ob.location.x, matrix_world_x: ob.matrix_world.translation.x};
C.view_layer.update();
return {after_write, after_view_layer_update_matrix_world_x: ob.matrix_world.translation.x};
