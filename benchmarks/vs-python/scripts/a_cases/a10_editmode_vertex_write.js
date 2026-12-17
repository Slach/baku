// A: Write mesh vertices through ob.data while the object is in Edit Mode
const ob = D.objects.get('Box');
C.view_layer.objects.active = ob;
bpy.ops.object.mode_set({mode: 'EDIT'});
const before = ob.data.vertices[0].co.x;
ob.data.vertices[0].co.x = 5.0;
const after_write = ob.data.vertices[0].co.x;
bpy.ops.object.mode_set({mode: 'OBJECT'});
return {before, after_write, after_leaving_edit_mode: ob.data.vertices[0].co.x};
