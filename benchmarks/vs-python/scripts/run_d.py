"""Experiment D: spatial checks. Run: python3 run_d.py  (d_setup.py must have produced work/d/d_scene.blend)"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *

W = os.path.join(H, "work", "d")
SCENE = os.path.join(W, "d_scene.blend")
SESSION = "h2h-d"
N = 7
CHECKS = os.path.join(SCRIPTS, "d_checks.py")
FIND = os.path.join(SCRIPTS, "d_baku_find.js")
out = {"n": N, "truth": json.load(open(os.path.join(W, "d_truth.json")))["defects"]}


def loc(path):
    """Lines the caller had to write: non-blank, not a comment, docstrings excluded."""
    n, in_doc = 0, False
    for line in open(path):
        s = line.strip()
        if s.count('"""') == 1:
            in_doc = not in_doc
            continue
        if in_doc or not s or s.startswith("#") or s.startswith("//") or s.startswith('"""'):
            continue
        n += 1
    return n


ba(SESSION, "session.shutdown")
r = ba(SESSION, "session.open", "--path", SCENE, cwd=W)
assert r["exit"] == 0, r
out["baku_cold_open_ms"] = r["wall_ms"]
w = Worker(SCENE, os.path.join(LOGS, "D_worker_process.log"), cwd=W)
out["worker_cold_start_ms"] = w.start_ms

cmds = {
    "spatial.clearance CrateHover/Sweep": ["spatial.clearance", "--a", "CrateHover", "--b", "Sweep"],
    "spatial.clearance BlockSunk/Plinth": ["spatial.clearance", "--a", "BlockSunk", "--b", "Plinth"],
    "scene.overlaps exact (all objects)": ["scene.overlaps", "--exact", "true"],
    "scene.overlaps exact (planted + floor)": ["scene.overlaps", "--exact", "true", "--objects", '["BlockSunk","Plinth","CrateHover","Sweep","OffFrame","Hidden"]'],
    "camera.project exact occlusion (all objects)": ["camera.project", "--exact", "true", "--occlusion", "true"],
    "camera.project exact occlusion (OffFrame, Hidden)": ["camera.project", "--exact", "true", "--occlusion", "true", "--objects", '["OffFrame","Hidden"]'],
    "lint --include-static --near-gap-mm 5": ["lint", "--include-static", "--near-gap-mm", "5"],
    "lint --include-static --near-gap-mm 5 --top 1000": ["lint", "--include-static", "--near-gap-mm", "5", "--top", "1000"],
}
times = {k: [] for k in list(cmds) + ["baku: d_baku_find.js (one script, scene-wide)", "baku: d_baku_find.js tool-reported", "python batch: d_checks.py",
                                      "python batch: script-reported", "python warm worker: d_checks.py", "python warm worker: script-reported"]}
last = {}
try:
    for i in range(N):
        for k, args in cmds.items():
            r = ba(SESSION, *args, cwd=W)
            assert r["exit"] == 0, r
            times[k].append(r["wall_ms"]); last[k] = r["stdout"]
        r = ba(SESSION, "script", FIND, "--root", W, cwd=W); assert r["exit"] == 0, r
        times["baku: d_baku_find.js (one script, scene-wide)"].append(r["wall_ms"]); last["find"] = json.loads(r["stdout"])
        times["baku: d_baku_find.js tool-reported"].append(last["find"]["summary"]["elapsed_ms"])
        r = batch(SCENE, CHECKS, [os.path.join(W, "py_batch.json")], cwd=W); assert r["exit"] == 0, r["stdout"][-3000:]
        times["python batch: d_checks.py"].append(r["wall_ms"])
        times["python batch: script-reported"].append(json.load(open(os.path.join(W, "py_batch.json")))["ms"]["total"])
        r = w.call_file(CHECKS, {"out": os.path.join(W, "py_worker.json")}); assert r["ok"], r["error"]
        times["python warm worker: d_checks.py"].append(r["wall_ms"])
        times["python warm worker: script-reported"].append(r["elapsed_ms"])
    # vertices-only variant of the Python gap, for the error discussion
    r = w.call_file(CHECKS, {"out": os.path.join(W, "py_worker_vertices_only.json"), "sample_m": 0}); assert r["ok"], r["error"]
    out["python_vertices_only"] = {k: json.load(open(os.path.join(W, "py_worker_vertices_only.json")))[k] for k in ("near_gaps", "contacts", "ms")}
    out["python_vertices_only"]["plinth_block"] = [c for c in json.load(open(os.path.join(W, "py_worker_vertices_only.json")))["crossings"] if "BlockSunk" in (c["a"], c["b"])]
finally:
    w.close()

py = json.load(open(os.path.join(W, "py_batch.json")))
out["wall_ms"] = {k: stats(v) for k, v in times.items()}
out["loc"] = {"python d_checks.py": loc(CHECKS), "baku d_baku_find.js": loc(FIND), "baku CLI": "one line per command"}
out["python_found"] = {"near_gaps": py["near_gaps"], "planted_crossing": [c for c in py["crossings"] if "BlockSunk" in (c["a"], c["b"])],
                       "crossings_total": len(py["crossings"]), "contacts": py["contacts"], "out_of_frame": py["out_of_frame"],
                       "hidden": py["hidden"], "ms": py["ms"]}
f = last["find"]["result"]
out["baku_find_found"] = {"near_gaps": f["near_gaps"], "planted_crossing": [c for c in f["crossings"] if "BlockSunk" in c["objects"]],
                          "crossings_total": len(f["crossings"]), "out_of_frame": f["out_of_frame"], "hidden": f["hidden"], "lint_counts": f["lint_counts"]}
lint20 = json.loads(last["lint --include-static --near-gap-mm 5"])
out["baku_lint_default_top"] = {"errors": lint20["errors"], "warnings": lint20["warnings"], "findings_returned": len(lint20["findings"]),
                                "kinds_returned": sorted({x["kind"] for x in lint20["findings"]}),
                                "hover_pair_in_returned_findings": any("CrateHover" in x["objects"] for x in lint20["findings"]),
                                "sunk_pair_in_returned_findings": any("BlockSunk" in x["objects"] for x in lint20["findings"])}
ov = json.loads(last["scene.overlaps exact (planted + floor)"])
out["baku_overlaps_planted"] = [{k: p[k] for k in ("a", "b", "contained", "intersecting_tris")} for p in ov["pairs"]]
ovall = json.loads(last["scene.overlaps exact (all objects)"])
out["baku_overlaps_all"] = {"overlap_count": ovall["overlap_count"], "contained_in_Sweep": sum(1 for p in ovall["pairs"] if p["contained"] and "Sweep" in (p["a"], p["b"])),
                            "surface_intersections": sum(1 for p in ovall["pairs"] if p["intersecting_tris"])}
cp = json.loads(last["camera.project exact occlusion (OffFrame, Hidden)"])
out["baku_camera_planted"] = [{"name": o["name"], "in_frame": o["in_frame"], "occlusion": o["occlusion"]} for o in cp["objects"]]
for k in cmds:
    log("D_baku_" + k.split(" (")[0].replace(" ", "_").replace("/", "-").replace("--", "") + ("_" + k.split("(")[1].rstrip(")").replace(" ", "_").replace(",", "") if "(" in k else "") + ".json", last[k])
log("D_baku_find.json", json.dumps(last["find"], indent=1))
log("D_python_checks.json", json.dumps(py, indent=1))

# ---- supplement: crossing beams, true gap 3.000 mm, far from any vertex -------------------------------------
PROBE = os.path.join(W, "d_probe.blend")
assert batch(None, os.path.join(SCRIPTS, "d_probe_setup.py"), [PROBE])["exit"] == 0
probe = {"true_gap_mm": 3.0}
for label, s in (("python sampled 20 mm grid", 0.02), ("python vertices only", 0)):
    p = os.path.join(W, "probe_py.json")
    r = batch(PROBE, CHECKS, [p, s], cwd=W); assert r["exit"] == 0, r["stdout"][-2000:]
    d = json.load(open(p))
    probe[label] = {"near_gaps": d["near_gaps"], "contacts": d["contacts"], "crossings": d["crossings"]}
ba(SESSION, "session.open", "--path", PROBE, cwd=W)
r = ba(SESSION, "spatial.clearance", "--a", "BeamA", "--b", "BeamB", cwd=W)
probe["baku spatial.clearance"] = json.loads(r["stdout"]) if r["exit"] == 0 else r["stderr"]
out["probe_crossing_beams"] = probe
ba(SESSION, "session.shutdown")

json.dump(out, open(os.path.join(LOGS, "D_summary.json"), "w"), indent=1)
print(json.dumps(out, indent=1))