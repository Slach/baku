// A: Write an animated property without keying it, then change frame
const ob = D.objects.get('Anim');
const sc = C.scene;
ob.location.z = 7.0;
const after_write = ob.location.z;
sc.frame_set(2);
return {after_write, after_frame_change: ob.location.z, frame: sc.frame_current};
