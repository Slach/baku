"""D supplement: a pair where vertex sampling fails. Two long beams crossing at right angles, 3.000 mm apart,
with the crossing far from any vertex.   blender -b --python-exit-code 1 --python d_probe_setup.py -- OUT.blend"""
import bpy, bmesh, sys
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
def beam(name, size, loc):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=size, verts=bm.verts)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    ob.location = loc
    sc.collection.objects.link(ob)
beam("BeamA", (2.0, 0.1, 0.1), (0.0, 0.0, 0.05))            # top face at z = 0.100
beam("BeamB", (0.1, 2.0, 0.1), (0.53, 0.37, 0.153))          # bottom face at z = 0.103 -> 3.000 mm gap
cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
cam.location = (0, -6, 2)
cam.rotation_euler = (1.25, 0, 0)
sc.collection.objects.link(cam)
sc.camera = cam
bpy.ops.wm.save_as_mainfile(filepath=sys.argv[sys.argv.index("--") + 1])