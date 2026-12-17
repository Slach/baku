// A: Write to the evaluated copy of an object instead of the original
const ob = D.objects.get('Box');
const dg = C.evaluated_depsgraph_get();
const ev = ob.evaluated_get(dg);
ev.location.x = 9.0;
const after_write = {evaluated: ev.location.x, original: ob.location.x};
ob.location.y = 0.25;
C.view_layer.update();
return {after_write, after_next_evaluation: {evaluated: ob.evaluated_get(dg).location.x, original: ob.location.x}};
