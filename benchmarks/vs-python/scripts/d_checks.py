"""D (Python arm): find floating, intersecting, out-of-frame and hidden objects with stock bpy.
Batch:  blender -b d_scene.blend --python-exit-code 1 --python d_checks.py -- OUT.json [SAMPLE_M]
Worker: exec with params {"out": path, "sample_m": 0.02}

Gap between two meshes: Blender has no exact mesh-to-mesh distance, so this samples one mesh (its vertices plus
a grid of points on triangles larger than SAMPLE_M) and asks the other mesh's BVH for the nearest surface point,
in both directions. The result is an upper bound on the true gap; SAMPLE_M = 0 means vertices only.
Penetration: for pairs whose triangles intersect (BVHTree.overlap), the deepest sample lying behind the other
mesh's surface (sign from the nearest face normal, so it assumes consistent outward normals)."""
import bpy, bmesh, sys, json, time
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from bpy_extras.object_utils import world_to_camera_view

_p = globals().get("params") or {}
_argv = sys.argv[sys.argv.index("--") + 1:] if ("--" in sys.argv and not _p) else []
OUT = _p.get("out") or _argv[0]
SAMPLE_M = float(_p.get("sample_m", _argv[1] if len(_argv) > 1 else 0.02))
NEAR_MM, CONTACT_MM = 5.0, 0.5
t0 = time.perf_counter()
sc = bpy.context.scene
dg = bpy.context.evaluated_depsgraph_get()


class Geo:
    """Evaluated, triangulated, world-space copy of a mesh object with a BVH."""

    def __init__(self, ob):
        eo = ob.evaluated_get(dg)
        bm = bmesh.new()
        bm.from_mesh(eo.to_mesh())
        eo.to_mesh_clear()
        bm.transform(eo.matrix_world)
        bmesh.ops.triangulate(bm, faces=bm.faces[:])
        self.name = ob.name
        self.bvh = BVHTree.FromBMesh(bm)
        self.verts = [v.co.copy() for v in bm.verts]
        self.lo = Vector([min(v[i] for v in self.verts) for i in range(3)])
        self.hi = Vector([max(v[i] for v in self.verts) for i in range(3)])
        self.big = []  # triangles that need extra sample points: (a, b, c, n)
        if SAMPLE_M > 0:
            for f in bm.faces:
                a, b, c = (v.co.copy() for v in f.verts)
                n = int(max((b - a).length, (c - a).length, (c - b).length) / SAMPLE_M)
                if n >= 2:
                    self.big.append((a, b, c, n))
        bm.free()

    def samples_in(self, lo, hi):
        def inside(p):
            return lo.x <= p.x <= hi.x and lo.y <= p.y <= hi.y and lo.z <= p.z <= hi.z
        pts = [p for p in self.verts if inside(p)]
        for a, b, c, n in self.big:
            if any(min(a[i], b[i], c[i]) > hi[i] or max(a[i], b[i], c[i]) < lo[i] for i in range(3)):
                continue
            ab, ac = (b - a) / n, (c - a) / n
            for i in range(n + 1):
                for j in range(n + 1 - i):
                    p = a + ab * i + ac * j
                    if inside(p):
                        pts.append(p)
        return pts


def one_way(A, B, margin):
    """Samples of A against B's surface: (smallest distance in front of it, largest distance behind it)."""
    m = Vector((margin, margin, margin))
    gap, depth = float("inf"), 0.0
    for p in A.samples_in(B.lo - m, B.hi + m):
        loc, nrm, _idx, d = B.bvh.find_nearest(p)
        if loc is None:
            continue
        if (p - loc).dot(nrm) < -1e-9:
            depth = max(depth, d)
        else:
            gap = min(gap, d)
    return gap, depth


geos = [Geo(ob) for ob in sc.objects if ob.type == "MESH" and not ob.hide_render]
t_build = time.perf_counter()
margin = NEAR_MM / 1000
near_gaps, crossings, contacts = [], [], []
for i, A in enumerate(geos):
    for B in geos[i + 1:]:
        if any(A.lo[k] - margin > B.hi[k] or B.lo[k] - margin > A.hi[k] for k in range(3)):
            continue
        tri_pairs = A.bvh.overlap(B.bvh)
        ga, da = one_way(A, B, margin)
        gb, db = one_way(B, A, margin)
        if tri_pairs:
            crossings.append({"a": A.name, "b": B.name, "intersecting_tri_pairs": len(tri_pairs), "depth_mm": round(max(da, db) * 1000, 3)})
        else:
            gap_mm = min(ga, gb) * 1000
            if gap_mm <= CONTACT_MM:
                contacts.append({"a": A.name, "b": B.name, "gap_mm": round(gap_mm, 3)})
            elif gap_mm <= NEAR_MM:
                near_gaps.append({"a": A.name, "b": B.name, "gap_mm": round(gap_mm, 3)})
t_pairs = time.perf_counter()

cam = sc.camera
origin = cam.matrix_world.translation.copy()
out_of_frame, hidden, partly_hidden = [], [], []
for g in geos:
    in_frame = []
    for p in g.verts:
        c = world_to_camera_view(sc, cam, p)
        if 0.0 <= c.x <= 1.0 and 0.0 <= c.y <= 1.0 and c.z > 0.0:
            in_frame.append(p)
    if not in_frame:  # vertex test: a large face crossing the frame with no vertex inside would be missed
        out_of_frame.append(g.name)
        continue
    picks = in_frame[::max(1, len(in_frame) // 300)]
    seen, blockers = 0, {}
    for p in picks:
        d = p - origin
        dist = d.length
        hit, _loc, _nrm, _idx, hob, _mat = sc.ray_cast(dg, origin, d / dist, distance=dist - 1e-4)
        if not hit or hob.name == g.name:
            seen += 1
        else:
            blockers[hob.name] = blockers.get(hob.name, 0) + 1
    row = {"object": g.name, "unoccluded_fraction": round(seen / len(picks), 3), "rays": len(picks),
           "occluders": sorted(blockers, key=blockers.get, reverse=True)[:3]}
    if seen == 0:
        hidden.append(row)
    elif row["unoccluded_fraction"] < 0.5:
        partly_hidden.append(row)
t_cam = time.perf_counter()

result = {"sample_m": SAMPLE_M, "objects": len(geos), "near_gaps": near_gaps, "crossings": sorted(crossings, key=lambda r: -r["depth_mm"]),
          "contacts": contacts, "out_of_frame": out_of_frame, "hidden": hidden, "partly_hidden": partly_hidden,
          "ms": {"build_bvh": round((t_build - t0) * 1000), "pairs": round((t_pairs - t_build) * 1000),
                 "camera": round((t_cam - t_pairs) * 1000), "total": round((t_cam - t0) * 1000)}}
with open(OUT, "w") as f:
    json.dump(result, f, indent=1)
print("D_CHECKS", json.dumps(result["ms"]), "near_gaps", near_gaps, "out_of_frame", out_of_frame, "hidden", [h["object"] for h in hidden])