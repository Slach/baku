// A: Write to an object linked from a library .blend
const ob = D.objects.get('LibProp');
ob.location.x = 4.0;
return {after_write: ob.location.x};
