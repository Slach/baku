// A: Set location.x to NaN
const ob = D.objects.get('Box');
ob.location.x = NaN;
const after_write = String(ob.location.x);
C.view_layer.update();
return {after_write, after_update_matrix_world: Array.from(ob.matrix_world.translation).map(String)};
