"""Experiment C supplement: Workbench like-for-like. Run: python3 run_c_wb.py
Baku's preset 'workbench' renders with Simplify subdivision 0 (the un-subdivided base meshes), so it is not the same
work as a stock Workbench render. This repeats the edit + 800x500 Workbench step with three arms, alternating:
warm Python worker, Baku preset 'workbench', Baku engine override BLENDER_WORKBENCH (full subdivision)."""
import json, os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *

N = 21
SESSION = "h2h-wb"
ROUND_PY, ROUND_JS = os.path.join(SCRIPTS, "c_round.py"), os.path.join(SCRIPTS, "c_round.js")
out = {}
for scene in ("mushroom", "heavy"):
    base = os.path.join(H, "work", "cwb", scene)
    shutil.rmtree(base, ignore_errors=True)
    os.makedirs(base)
    pw, pb = os.path.join(base, "worker.blend"), os.path.join(base, "baku.blend")
    shutil.copy(os.path.join(H, "work", scene + ".blend"), pw)
    shutil.copy(os.path.join(H, "work", scene + ".blend"), pb)
    w = Worker(pw, os.path.join(LOGS, f"C_wb_{scene}_worker_process.log"), cwd=base)
    ba(SESSION, "session.shutdown")
    assert ba(SESSION, "session.open", "--path", pb, cwd=base)["exit"] == 0
    rows = {"worker (stock Workbench, full subdivision)": [], "baku preset workbench (subdivision 0)": [], "baku engine BLENDER_WORKBENCH (full subdivision)": []}
    tool = {k: [] for k in rows}
    try:
        for i in range(N):
            order = [0, 1, 2][i % 3:] + [0, 1, 2][:i % 3]
            for j in order:
                if j == 0:
                    r = w.call_file(ROUND_PY, {"mode": "wb", "out": os.path.join(base, "worker.png")}); assert r["ok"], r["error"]
                    rows["worker (stock Workbench, full subdivision)"].append(r["wall_ms"]); tool["worker (stock Workbench, full subdivision)"].append(r["elapsed_ms"])
                else:
                    mode, key = ("wb", "baku preset workbench (subdivision 0)") if j == 1 else ("wb_engine", "baku engine BLENDER_WORKBENCH (full subdivision)")
                    r = ba(SESSION, "script", ROUND_JS, "--root", base, "--params", json.dumps({"mode": mode, "out": os.path.join(base, mode + ".png")}), cwd=base)
                    assert r["exit"] == 0, r["stderr"]
                    rows[key].append(r["wall_ms"]); tool[key].append(json.loads(r["stdout"])["summary"]["elapsed_ms"])
    finally:
        w.close()
    d = ba(SESSION, "image", "diff", os.path.join(base, "worker.png"), os.path.join(base, "wb_engine.png"))
    d2 = ba(SESSION, "image", "diff", os.path.join(base, "worker.png"), os.path.join(base, "wb.png"))
    pick = lambda r: {k: json.loads(r["stdout"])[k] for k in ("identical", "changed_pct", "mae", "max_abs_diff")} if r["exit"] == 0 else r["stderr"]
    ba(SESSION, "session.shutdown")
    out[scene] = {"n_steady": N - 1, "first_wall_ms": {k: v[0] for k, v in rows.items()}, "steady_wall_ms": {k: stats(v[1:]) for k, v in rows.items()},
                  "steady_tool_ms": {k: stats(v[1:]) for k, v in tool.items()},
                  "image_diff worker vs baku engine override": pick(d), "image_diff worker vs baku preset": pick(d2)}
    shutil.rmtree(base, ignore_errors=True)
json.dump(out, open(os.path.join(LOGS, "C_wb_like_for_like.json"), "w"), indent=1)
print(json.dumps(out, indent=1))