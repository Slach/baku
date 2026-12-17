// A: Write a property that has a driver
const ob = D.objects.get('Driven');
ob.location.y = 5.0;
const after_write = ob.location.y;
C.view_layer.update();
const after_view_layer_update = ob.location.y;
C.scene.frame_set(C.scene.frame_current);
return {after_write, after_view_layer_update, after_frame_set: ob.location.y};
