"""A supplement: does Principled Roughness = 99 render differently from 1.0 in stock Cycles?
    blender -b a_scene.blend --python-exit-code 1 --python a_roughness_render.py -- OUTDIR"""
import bpy, sys, os, hashlib
out = sys.argv[sys.argv.index("--") + 1]
sc = bpy.context.scene
cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
sc.collection.objects.link(cam)
cam.location = (0, -4, 1.5)
cam.rotation_euler = (1.2, 0, 0)
sc.camera = cam
sun = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", "SUN"))
sun.rotation_euler = (0.6, 0.3, 0)
sc.collection.objects.link(sun)
sc.render.engine = "CYCLES"
sc.cycles.device = "CPU"
sc.cycles.samples = 16
sc.cycles.use_denoising = False
sc.cycles.use_adaptive_sampling = False
sc.cycles.seed = 1
sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 96, 64, 100
mat = bpy.data.materials["Mat"]
bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
bsdf.inputs["Metallic"].default_value = 1.0  # make roughness visible
digests = {}
for r in (0.5, 1.0, 99.0):
    bsdf.inputs["Roughness"].default_value = r
    sc.render.filepath = os.path.join(out, f"rough_{r}.png")
    bpy.ops.render.render(write_still=True)
    digests[r] = hashlib.sha256(open(sc.render.filepath, "rb").read()).hexdigest()[:16]
    os.remove(sc.render.filepath)
print("ROUGHNESS_RENDER sha256[:16]", digests, "| 99.0 identical to 1.0:", digests[99.0] == digests[1.0], "| 0.5 identical to 1.0:", digests[0.5] == digests[1.0])