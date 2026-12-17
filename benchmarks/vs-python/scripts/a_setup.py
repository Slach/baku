"""Builds the small test scene for experiment A with stock Blender.
    blender -b --python a_setup.py --python-exit-code 1 -- OUTDIR
Writes OUTDIR/a_lib.blend (library) and OUTDIR/a_scene.blend."""
import bpy, sys, os

out = sys.argv[sys.argv.index("--") + 1]

# Library file with one object, linked into the test scene.
bpy.ops.wm.read_factory_settings(use_empty=True)
me = bpy.data.meshes.new("LibMesh")
me.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [], [(0, 1, 2)])
lp = bpy.data.objects.new("LibProp", me)
bpy.context.scene.collection.objects.link(lp)
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out, "a_lib.blend"))

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene


def cube(name, loc):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc)
    ob = bpy.context.object
    ob.name = name
    return ob


box = cube("Box", (0, 0, 0))
box.modifiers.new("Subsurf", "SUBSURF").levels = 1
target = cube("Target", (3, 0, 0))
driven = cube("Driven", (0, 3, 0))
anim = cube("Anim", (0, -3, 0))

# Material: an RGB node linked into Principled Base Color.
mat = bpy.data.materials.new("Mat")
mat.use_nodes = True
nt = mat.node_tree
bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
rgb = nt.nodes.new("ShaderNodeRGB")
rgb.name = "Tint"
rgb.outputs[0].default_value = (0.0, 0.5, 0.0, 1.0)
nt.links.new(rgb.outputs[0], bsdf.inputs["Base Color"])
bsdf.inputs["Roughness"].default_value = 0.5
box.data.materials.append(mat)

# Driver: Driven.location.y = Box.location.x + 2 (a simple expression, no Python needed).
fc = driven.driver_add("location", 1)
fc.driver.type = "SCRIPTED"
v = fc.driver.variables.new()
v.name = "var"
v.type = "TRANSFORMS"
v.targets[0].id = box
v.targets[0].transform_type = "LOC_X"
fc.driver.expression = "var + 2"

# Animation: Anim.location.z keyed 0 at frame 1 and 2 at frame 21.
anim.location.z = 0.0
anim.keyframe_insert("location", index=2, frame=1)
anim.location.z = 2.0
anim.keyframe_insert("location", index=2, frame=21)
sc.frame_set(1)

# Linked library object.
with bpy.data.libraries.load(os.path.join(out, "a_lib.blend"), link=True) as (src, dst):
    dst.objects = ["LibProp"]
sc.collection.objects.link(bpy.data.objects["LibProp"])

bpy.context.view_layer.update()
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out, "a_scene.blend"))
print("BUILT", [o.name for o in bpy.data.objects], "Driven.y", driven.location.y, "Anim.z", anim.location.z)