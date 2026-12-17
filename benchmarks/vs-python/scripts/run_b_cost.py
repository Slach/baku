"""Experiment B, cost of rollback on the heavier scenes. Run: python3 run_b_cost.py
heavy.blend: 421k evaluated triangles from Subsurf (1.3 MB file). heavy_applied.blend: same triangles as real mesh data."""
import json, os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *

W = os.path.join(H, "work", "b")
SESSION = "h2h-b"
SCENE = os.path.join(W, "b_scene.blend")
CKPT = os.path.join(W, "worker_checkpoint.blend")
FAIL_PY, FAIL_JS = os.path.join(SCRIPTS, "b_fail.py"), os.path.join(SCRIPTS, "b_fail.js")
N = 7
EVAL_PY = "import bpy\nbpy.context.view_layer.update()\nresult = len(bpy.context.evaluated_depsgraph_get().objects)"
EVAL_JS = "C.view_layer.update();\nreturn C.evaluated_depsgraph_get().objects.length;"
out = {}
for scene in ("heavy", "heavy_applied"):
    shutil.rmtree(W, ignore_errors=True)
    os.makedirs(W)
    shutil.copy(os.path.join(H, "work", scene + ".blend"), SCENE)
    assert batch(None, os.path.join(SCRIPTS, "b_setup.py"), [W])["exit"] == 0
    w = Worker(SCENE, os.path.join(LOGS, f"B_cost_worker_{scene}.log"), cwd=W)
    assert ba(SESSION, "session.open", "--path", SCENE, cwd=W)["exit"] == 0
    rows = {}
    def rec(k, r, tool_key=None):
        rows.setdefault(k, []).append(r["wall_ms"])
    try:
        w.call(EVAL_PY); ba(SESSION, "script", "--root", W, "-", cwd=W, stdin=EVAL_JS)  # both start evaluated
        for i in range(N):
            # --- warm worker: revert_mainfile after a failure
            assert not w.call_file(FAIL_PY, {"root": W})["ok"]
            r = w.call("import bpy\nbpy.ops.wm.revert_mainfile()"); assert r["ok"], r; rec("worker: wm.revert_mainfile", r)
            r = w.call(EVAL_PY); assert r["ok"], r; rec("worker: first view_layer.update() after revert", r)
            # --- warm worker: checkpoint before, reopen after
            r = w.call(f"import bpy\nbpy.ops.wm.save_as_mainfile(filepath={CKPT!r}, copy=True)"); assert r["ok"], r; rec("worker: checkpoint save (paid before every script)", r)
            assert not w.call_file(FAIL_PY, {"root": W})["ok"]
            r = w.call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={CKPT!r})"); assert r["ok"], r; rec("worker: reopen checkpoint", r)
            r = w.call(EVAL_PY); assert r["ok"], r; rec("worker: first view_layer.update() after reopen", r)
            assert w.call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={SCENE!r})")["ok"]
            w.call(EVAL_PY)
            # --- Baku: default rollback of a failed script
            r = ba(SESSION, "script", FAIL_JS, "--root", W, "--params", json.dumps({"root": W}), cwd=W); assert r["exit"] == 1; rec("baku: failed script incl. rollback (whole ba call)", r)
            rows.setdefault("baku: failed script, tool-reported ms", []).append(json.loads(r["stderr"])["ms"])
            r = ba(SESSION, "script", "--root", W, "-", cwd=W, stdin=EVAL_JS); assert r["exit"] == 0, r; rec("baku: first view_layer.update() after rollback (whole ba call)", r)
            # --- Baku: explicit snapshot
            r = ba(SESSION, "snapshot.save", "--name", "ck", cwd=W); assert r["exit"] == 0, r; rec("baku: snapshot.save", r)
            r = ba(SESSION, "snapshot.restore", "--name", "ck", cwd=W); assert r["exit"] == 0, r; rec("baku: snapshot.restore", r)
            r = ba(SESSION, "script", "--root", W, "-", cwd=W, stdin=EVAL_JS); assert r["exit"] == 0, r; rec("baku: first view_layer.update() after snapshot.restore (whole ba call)", r)
            r = ba(SESSION, "session.ping", cwd=W); rec("baku: session.ping (CLI floor)", r)
    finally:
        w.close()
        ba(SESSION, "session.shutdown")
    out[scene] = {"blend_bytes": os.path.getsize(SCENE), "n": N, "wall_ms": {k: dict(stats(v), raw=v) for k, v in rows.items()}}
json.dump(out, open(os.path.join(LOGS, "B_cost_summary.json"), "w"), indent=1)
for scene, d in out.items():
    print(scene, d["blend_bytes"], "bytes")
    for k, v in d["wall_ms"].items():
        print(f"  {k:70s} median {v['median']:8.1f}  p95 {v['p95']:8.1f}  n {v['n']}")