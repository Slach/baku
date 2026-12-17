// C: one edit-and-preview step for Baku. params: {mode: 'edit' | 'wb' | 'wb_engine' | 'cycles', out: '/abs/out.png', attach?: 'none' | 'small' | 'full'}
const ob = D.objects.get('Spot0');
ob.location.x = ob.location.x + 0.001;
let r = null;
const attach = params.attach ?? 'none';
if (params.mode === 'wb') r = await ba.render.frame({path: params.out, preset: 'workbench', width: 800, height: 500, attach});
if (params.mode === 'wb_engine') r = await ba.render.frame({path: params.out, engine: 'BLENDER_WORKBENCH', width: 800, height: 500, attach}); // stock Workbench at full subdivision
if (params.mode === 'cycles') r = await ba.render.frame({path: params.out, width: 960, height: 600, samples: 32, device: 'GPU', attach});
return {mode: params.mode, x: Math.round(ob.location.x * 1e4) / 1e4, render: r};