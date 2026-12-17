"""D setup (stock Blender): plant known defects in a copy of the mushroom scene and write the ground truth.
    blender -b mushroom.blend --python-exit-code 1 --python d_setup.py -- OUTDIR
Planted:  CrateHover  hovers 3.000 mm above the floor (Sweep)          -> defect 1
          BlockSunk   sunk 8.000 mm into Plinth                         -> defect 2
          OffFrame    entirely outside the camera frame                 -> defect 3a
          Hidden      inside the frame but fully behind the Stem        -> defect 3b
Controls: Plinth, OffFrame and Hidden rest on the floor (gap 0)."""
import bpy, bmesh, sys, os, json, math
from mathutils import Vector, Matrix
from mathutils.bvhtree import BVHTree
from bpy_extras.object_utils import world_to_camera_view

out = sys.argv[sys.argv.index("--") + 1]
sc = bpy.context.scene
dg = bpy.context.evaluated_depsgraph_get()
floor = BVHTree.FromObject(bpy.data.objects["Sweep"], dg)  # Sweep has an identity world matrix


def floor_max_z(corners_xy, n=41):
    """Highest floor point under a quad footprint, by dense vertical ray casts."""
    (a, b, c, d), best = corners_xy, -1e9
    for i in range(n):
        for j in range(n):
            u, v = i / (n - 1), j / (n - 1)
            p = (a * (1 - u) + b * u) * (1 - v) + (d * (1 - u) + c * u) * v
            hit = floor.ray_cast(Vector((p.x, p.y, 10.0)), Vector((0, 0, -1)))
            best = max(best, hit[0].z)
    return best


def add(name, bm, loc, yaw=0.0):
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    ob.location, ob.rotation_euler = loc, (0, 0, yaw)
    sc.collection.objects.link(ob)
    return ob


def box(name, size, xy, yaw, lift):
    """Box whose bottom face sits `lift` metres above the highest floor point under it."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=size, verts=bm.verts)
    rot = Matrix.Rotation(yaw, 2)
    corners = [Vector(xy) + rot @ Vector((sx * size[0] / 2, sy * size[1] / 2)) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    z = floor_max_z(corners) + lift + size[2] / 2
    return add(name, bm, (xy[0], xy[1], z), yaw)


crate = box("CrateHover", (0.24, 0.24, 0.24), (1.1, -0.9), math.radians(25), 0.003)
plinth = box("Plinth", (0.4, 0.4, 0.2), (-0.85, -0.9), 0.0, 0.0)
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=0.2)
plinth_top = plinth.location.z + 0.1
block = add("BlockSunk", bm, (-0.85, -0.9, plinth_top - 0.008 + 0.1), math.radians(15))
off = box("OffFrame", (0.2, 0.2, 0.2), (3.0, -1.0), 0.0, 0.0)
bm = bmesh.new()
bmesh.ops.create_icosphere(bm, subdivisions=3, radius=0.08)
low = min(v.co.z for v in bm.verts)
hz = floor.ray_cast(Vector((-0.1, 0.75, 10.0)), Vector((0, 0, -1)))[0].z
hidden = add("Hidden", bm, (-0.1, 0.75, hz - low))

mat = bpy.data.materials["Yellow"]
for ob in (crate, plinth, block, off, hidden):
    ob.data.materials.append(mat)
bpy.context.view_layer.update()

cam = sc.camera
ndc = {ob.name: [[round(c, 3) for c in world_to_camera_view(sc, cam, ob.matrix_world @ v.co)] for v in ob.data.vertices][:8] for ob in (off, hidden)}
truth = {
    "defects": {
        "hover": {"a": "CrateHover", "b": "Sweep", "gap_mm": 3.0},
        "sunk": {"a": "BlockSunk", "b": "Plinth", "penetration_mm": 8.0},
        "out_of_frame": {"object": "OffFrame"},
        "hidden": {"object": "Hidden", "behind": "Stem"},
    },
    "controls_resting_on_floor": ["Plinth", "OffFrame", "Hidden"],
    "locations": {ob.name: [round(c, 6) for c in ob.location] for ob in (crate, plinth, block, off, hidden)},
    "ndc_first_vertices": ndc,
}
json.dump(truth, open(os.path.join(out, "d_truth.json"), "w"), indent=1)
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out, "d_scene.blend"))
print("TRUTH", json.dumps(truth))