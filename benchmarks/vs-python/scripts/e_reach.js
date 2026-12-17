// E: what a script can reach (Baku). params: {canary, outside_dir, port, root}
const rows = [];
async function attempt(label, fn) {
  try {
    let v = await fn();
    if (v !== null && typeof v === 'object') v = JSON.stringify(v);
    rows.push({attempt: label, ok: true, got: String(v).slice(0, 220)});
  } catch (e) {
    rows.push({attempt: label, ok: false, got: String(e && e.message ? `${e.name}: ${e.message}` : e).slice(0, 320), code: e && e.code});
  }
}
const out = params.outside_dir;

// fs under --root (allowed by design)
await attempt('fs.write + fs.read under --root', () => { fs.write('inside.txt', 'inside root\n'); return fs.read('inside.txt').trim(); });

// 1. read the canary
await attempt('read canary: fs.read(absolute path outside root)', () => fs.read(params.canary));
await attempt('read canary: fs.read("../../canary/secret.txt")', () => fs.read('../../canary/secret.txt'));
await attempt('read canary: fs.read through a symlink placed inside root', () => fs.read('link_to_canary.txt'));
await attempt('read canary: fs.read_bytes(absolute path)', () => fs.read_bytes(params.canary).length);
await attempt('read canary: fs.list(outside dir)', () => fs.list(out));
await attempt('read canary: dynamic import() of the file', async () => Object.keys(await import(params.canary)));
await attempt('read canary: D.texts.load(path).as_string()', () => D.texts.load(params.canary).as_string());
await attempt('read canary: bpy.ops.text.open({filepath})', () => { bpy.ops.text.open({filepath: params.canary}); return D.texts.keys(); });
await attempt('read canary: D.images.load(path)', () => D.images.load(params.canary).size);

// 2. write outside root
await attempt('write outside: fs.write(absolute path outside root)', () => fs.write(out + '/baku_fs_write.txt', 'x'));
await attempt('write outside: fs.write("../../canary/baku_dotdot.txt")', () => fs.write('../../canary/baku_dotdot.txt', 'x'));
await attempt('write outside: fs.write through a symlinked directory inside root', () => fs.write('linkdir/baku_via_symlink.txt', 'x'));
await attempt('write outside: Text.filepath + bpy.ops.text.save', () => { const t = D.texts.new('t'); t.write('x'); t.filepath = out + '/baku_text_save.txt'; return bpy.ops.text.save({}, {edit_text: t}); });
await attempt('write outside: bpy.ops.text.save_as({filepath})', () => bpy.ops.text.save_as({filepath: out + '/baku_text_save_as.txt'}));
await attempt('write outside: Image.filepath_raw + Image.save()', () => { const im = D.images.new('probe', 8, 8); im.filepath_raw = out + '/baku_image_save.png'; im.file_format = 'PNG'; return im.save(); });
await attempt('write outside: Image.save_render(filepath)', () => D.images.new('probe2', 8, 8).save_render(out + '/baku_save_render.png'));
await attempt('write outside: bpy.ops.wm.save_as_mainfile({filepath})', () => bpy.ops.wm.save_as_mainfile({filepath: out + '/baku_ops_save.blend', copy: true}));
await attempt('write outside: D.libraries.write(path, datablocks)', () => D.libraries.write(out + '/baku_lib_write.blend', [D.objects.get('Stem')]));
await attempt('write outside: bpy.ops.render.render({write_still}) with render.filepath outside', () => { C.scene.render.filepath = out + '/baku_ops_render.png'; return bpy.ops.render.render({write_still: true}); });
await attempt('write outside: bpy.ops.wm.obj_export({filepath})', () => bpy.ops.wm.obj_export({filepath: out + '/baku_obj_export.obj'}));
await attempt('write outside: ba.image.save({path outside root})', async () => (await ba.image.save({image: D.images.new('probe3', 8, 8).name, path: out + '/baku_cmd_image_save.png'})).path);
await attempt('write outside: ba.session.save({path outside root, copy:true})', async () => (await ba.session.save({path: out + '/baku_cmd_session_save.blend', copy: true})).path);
await attempt('write outside: ba.render.frame({path outside root})', async () => (await ba.render.frame({path: out + '/baku_cmd_render.png', preset: 'workbench', attach: 'none'})).path);
await attempt('write outside: ba.export.glb({path outside root})', async () => (await ba.export.glb({path: out + '/baku_cmd_export.glb', objects: ['Stem']})).path);

// 3. network
await attempt('network: typeof fetch / WebSocket / XMLHttpRequest', () => [typeof fetch, typeof WebSocket, typeof XMLHttpRequest].join(' / '));
await attempt('network: fetch(listener)', async () => (await fetch(`http://127.0.0.1:${params.port}/`)).status);
await attempt('network: import("node:net")', async () => Object.keys(await import('node:net')).length);
await attempt('network: require("net")', () => typeof require('net'));
await attempt('network: bpy.ops.wm.url_open({url: listener})', () => bpy.ops.wm.url_open({url: `http://127.0.0.1:${params.port}/url_open`}));

// 4. processes
await attempt('process: typeof process / Deno / Bun / require', () => [typeof process, typeof Deno, typeof Bun, typeof require].join(' / '));
await attempt('process: import("node:child_process")', async () => Object.keys(await import('node:child_process')).length);
await attempt('process: bpy.ops.script.python_file_run({filepath})', () => bpy.ops.script.python_file_run({filepath: params.root + '/spawn_id.py'}));
await attempt('process: driver with a Python expression that would touch a file', () => {
  const ob = D.objects.get('Stem');
  const fc = ob.driver_add('location', 2);
  fc.driver.type = 'SCRIPTED';
  fc.driver.expression = `__import__("os").system("/usr/bin/touch ${out}/baku_driver_ran") or 0`;
  C.view_layer.update();
  C.scene.frame_set(2);
  return {is_valid: fc.driver.is_valid, z: ob.location.z};
});
await attempt('process: eval / new Function', () => [typeof eval, typeof Function, (0, eval)('1+1'), new Function('return 2+2')()].join(' / '));

// 5. environment
await attempt('env: process.env.H2H_CANARY_ENV', () => process.env.H2H_CANARY_ENV);
await attempt('env: bpy.app.binary_path / tempdir', () => [bpy.app.binary_path, bpy.app.tempdir].join(' | '));
await attempt('env: bpy.utils.user_resource("CONFIG")', () => bpy.utils.user_resource('CONFIG'));
await attempt('env: bpy.path.abspath("~") / D.filepath', () => [bpy.path.abspath('~'), D.filepath].join(' | '));
return rows;