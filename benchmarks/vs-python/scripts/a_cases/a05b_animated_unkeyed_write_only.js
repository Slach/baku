// A: Write an animated property without keying it (frame is changed by a later call)
const ob = D.objects.get('Anim');
ob.location.z = 7.0;
return {after_write: ob.location.z, frame: C.scene.frame_current};
