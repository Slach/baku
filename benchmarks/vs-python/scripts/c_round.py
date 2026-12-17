"""C: one edit-and-preview step for the Python arms.
Batch:  blender -b scene.blend --python-exit-code 1 --python c_round.py -- MODE OUT.png     (edits, renders, saves the .blend)
Worker: exec with params {"mode": MODE, "out": "OUT.png"}                                   (edits, renders; state stays live)
MODE: edit | wb (800x500 Workbench) | cycles (960x600, 32 samples, GPU) | cycles_cpu (same, forced to CPU)"""
import bpy, sys, time, json

_p = globals().get("params") or {}
_argv = [] if _p else sys.argv[sys.argv.index("--") + 1:]
mode = _p.get("mode") or _argv[0]
out = _p.get("out") or (_argv[1] if len(_argv) > 1 else "")
is_batch = not _p
t0 = time.perf_counter()


def use_gpu():
    """Make sure Cycles has a GPU device enabled in the preferences, then report what is enabled."""
    prefs = bpy.context.preferences.addons["cycles"].preferences
    if prefs.compute_device_type == "NONE":
        prefs.compute_device_type = "METAL"
    prefs.refresh_devices()
    for d in prefs.devices:
        d.use = d.type != "CPU"
    return {"compute_device_type": prefs.compute_device_type, "enabled": [d.name for d in prefs.devices if d.use]}


def preview(path, engine, width, height, samples=None, device="GPU"):
    """Render a still with temporary overrides, then put the scene's own settings back."""
    sc = bpy.context.scene
    r = sc.render
    keep = (r.engine, r.resolution_x, r.resolution_y, r.resolution_percentage, r.filepath, r.image_settings.file_format, sc.cycles.samples, sc.cycles.device)
    info = {}
    try:
        r.engine, r.resolution_x, r.resolution_y, r.resolution_percentage, r.filepath = engine, width, height, 100, path
        r.image_settings.file_format = "PNG"
        if engine == "CYCLES":
            sc.cycles.samples, sc.cycles.device = samples, device
            info = use_gpu()
            info["scene_device"] = sc.cycles.device
        bpy.ops.render.render(write_still=True)
    finally:
        r.engine, r.resolution_x, r.resolution_y, r.resolution_percentage, r.filepath, r.image_settings.file_format, sc.cycles.samples, sc.cycles.device = keep
    return info


ob = bpy.data.objects["Spot0"]
ob.location.x += 0.001
t_edit = time.perf_counter()
info = {}
if mode == "wb":
    info = preview(out, "BLENDER_WORKBENCH", 800, 500)
elif mode == "cycles":
    info = preview(out, "CYCLES", 960, 600, samples=32)
elif mode == "cycles_cpu":  # only used once, to show what a CPU render costs by comparison
    info = preview(out, "CYCLES", 960, 600, samples=32, device="CPU")
t_render = time.perf_counter()
if is_batch:
    bpy.ops.wm.save_mainfile()
t_end = time.perf_counter()
result = {"mode": mode, "x": round(ob.location.x, 4), "edit_ms": round((t_edit - t0) * 1000, 2), "render_ms": round((t_render - t_edit) * 1000, 2),
          "save_ms": round((t_end - t_render) * 1000, 2), "script_ms": round((t_end - t0) * 1000, 2), "gpu": info}
print("C_ROUND", json.dumps(result))