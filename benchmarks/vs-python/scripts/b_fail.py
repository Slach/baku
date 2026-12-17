"""B: a script that fails halfway (Python arms).
Batch:  blender -b b_scene.blend --python-exit-code 1 --python b_fail.py -- WORKDIR [save]
Worker: exec with params {"root": WORKDIR, "save": bool}"""
import bpy, sys, os
_p = globals().get("params") or {}
root = _p.get("root") or sys.argv[sys.argv.index("--") + 1]
save = _p.get("save") or (sys.argv[-1] == "save")

for i in range(5):
    ob = bpy.data.objects.new(f"Extra{i}", bpy.data.meshes.new(f"Extra{i}"))
    bpy.context.scene.collection.objects.link(ob)

mat = bpy.data.materials["Magenta"]
bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
bsdf.inputs["Base Color"].default_value = (0.0, 0.0, 1.0, 1.0)

img = bpy.data.images.new("Tex", 64, 64)
img.filepath_raw = os.path.join(root, "tex.png")
img.file_format = "PNG"
img.save()

with open(os.path.join(root, "notes.txt"), "w") as f:
    f.write("overwritten by the failing script\n")

if save:
    bpy.ops.wm.save_mainfile()

raise RuntimeError("deliberate failure after the edits")