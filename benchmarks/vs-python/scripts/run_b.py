"""Experiment B: a script that fails halfway, and what rollback costs. Run: python3 run_b.py"""
import json, os, shutil, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *

W = os.path.join(H, "work", "b")
SESSION = "h2h-b"
SRC = {"mushroom": os.path.join(H, "work", "mushroom.blend"), "heavy": os.path.join(H, "work", "heavy.blend")}
SCENE = os.path.join(W, "b_scene.blend")
FAIL_PY, FAIL_JS = os.path.join(SCRIPTS, "b_fail.py"), os.path.join(SCRIPTS, "b_fail.js")
STATE_PY = open(os.path.join(SCRIPTS, "b_state.py")).read()
STATE_JS = os.path.join(SCRIPTS, "b_state.js")
out = {}


def fresh(scene="mushroom"):
    shutil.rmtree(W, ignore_errors=True)
    os.makedirs(W)
    shutil.copy(SRC[scene], SCENE)
    r = batch(None, os.path.join(SCRIPTS, "b_setup.py"), [W])
    assert r["exit"] == 0, r["stdout"]


def hashes():
    return {n: sha256(os.path.join(W, n))[:16] for n in ("tex.png", "notes.txt", "b_scene.blend", "b_render.png")}


def tail(text, n=12):
    return "\n".join([l for l in text.splitlines() if l.strip() and "BlenderMCP" not in l and "| Read blend" not in l][-n:])


def ba_state():
    r = ba(SESSION, "script", STATE_JS, "--root", W, cwd=W)
    return json.loads(r["stdout"])["result"] if r["exit"] == 0 else r["stderr"]


# ---- Arm 1: batch -------------------------------------------------------------------------------
for variant, args in (("batch", [W]), ("batch_save_then_throw", [W, "save"])):
    fresh()
    before = hashes()
    r = batch(SCENE, FAIL_PY, args, cwd=W)
    out[variant] = {"exit": r["exit"], "caller_got": tail(r["stdout"] + r["stderr"]), "hash_before": before, "hash_after": hashes(),
                    "live_scene": "none (process exited)"}

# ---- Arm 2: warm worker, no rollback --------------------------------------------------------------
fresh()
w = Worker(SCENE, os.path.join(LOGS, "B_worker_process.log"), cwd=W)
try:
    before, sb = hashes(), w.call(STATE_PY)["result"]
    r = w.call_file(FAIL_PY, {"root": W})
    out["worker"] = {"exit": 0 if r["ok"] else 1, "caller_got": r["error"], "elapsed_ms": r["elapsed_ms"], "hash_before": before, "hash_after": hashes(),
                     "state_before": sb, "state_after": w.call(STATE_PY)["result"]}

    # ---- Worker rollback strategy 1: undo push / undo in background mode ------------------------------
    assert w.call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={SCENE!r})")["ok"]
    shutil.copy(SRC["mushroom"], SCENE)  # nothing saved it, but keep the file pristine
    r = batch(None, os.path.join(SCRIPTS, "b_setup.py"), [W])
    before, sb = hashes(), w.call(STATE_PY)["result"]
    push = w.call("import bpy\nresult = repr(bpy.ops.ed.undo_push(message='before script'))")
    fail = w.call_file(FAIL_PY, {"root": W})
    undo = w.call("import bpy\nresult = repr(bpy.ops.ed.undo())")
    out["worker_undo"] = {"undo_push": push["result"] if push["ok"] else push["error"], "script_ok": fail["ok"],
                          "undo": undo["result"] if undo["ok"] else undo["error"], "undo_stdout": undo["stdout"],
                          "hash_before": before, "hash_after": hashes(), "state_before": sb, "state_after": w.call(STATE_PY)["result"]}

    # ---- Worker rollback strategy 2: wm.revert_mainfile (needs a saved file; loses unsaved good edits) --
    assert w.call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={SCENE!r})")["ok"]
    r = batch(None, os.path.join(SCRIPTS, "b_setup.py"), [W])
    good = w.call("import bpy\nbpy.data.objects['Spot0'].location.x += 0.01\nresult = round(bpy.data.objects['Spot0'].location.x, 4)")
    before, sb = hashes(), w.call(STATE_PY)["result"]
    fail = w.call_file(FAIL_PY, {"root": W})
    rev = w.call("import bpy\nresult = repr(bpy.ops.wm.revert_mainfile())")
    out["worker_revert_mainfile"] = {"unsaved_good_edit_spot0_x": good["result"], "script_ok": fail["ok"],
                                     "revert": rev["result"] if rev["ok"] else rev["error"], "revert_wall_ms": rev["wall_ms"],
                                     "hash_before": before, "hash_after": hashes(), "state_before": sb, "state_after": w.call(STATE_PY)["result"]}

    # ---- Worker rollback strategy 3: checkpoint .blend before every script, reopen it on failure ------
    assert w.call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={SCENE!r})")["ok"]
    r = batch(None, os.path.join(SCRIPTS, "b_setup.py"), [W])
    good = w.call("import bpy\nbpy.data.objects['Spot0'].location.x += 0.01\nresult = round(bpy.data.objects['Spot0'].location.x, 4)")
    CKPT = os.path.join(W, "worker_checkpoint.blend")
    before, sb = hashes(), w.call(STATE_PY)["result"]
    ck = w.call(f"import bpy\nresult = repr(bpy.ops.wm.save_as_mainfile(filepath={CKPT!r}, copy=True))")
    fail = w.call_file(FAIL_PY, {"root": W})
    rest = w.call(f"import bpy\nresult = repr(bpy.ops.wm.open_mainfile(filepath={CKPT!r}))")
    out["worker_checkpoint_reopen"] = {"unsaved_good_edit_spot0_x": good["result"], "checkpoint": ck["result"] if ck["ok"] else ck["error"],
                                       "checkpoint_wall_ms": ck["wall_ms"], "script_ok": fail["ok"],
                                       "restore": rest["result"] if rest["ok"] else rest["error"], "restore_wall_ms": rest["wall_ms"],
                                       "hash_before": before, "hash_after": hashes(), "state_before": sb, "state_after": w.call(STATE_PY)["result"]}
finally:
    w.close()

# ---- Arm 3: Baku ------------------------------------------------------------------------------------
for variant, params in (("baku", {}), ("baku_save_then_throw", {"save": True}), ("baku_render_then_throw", {"render": True})):
    fresh()
    assert ba(SESSION, "session.open", "--path", SCENE, cwd=W)["exit"] == 0
    before, sb = hashes(), ba_state()
    r = ba(SESSION, "script", FAIL_JS, "--root", W, "--params", json.dumps(dict(params, root=W)), cwd=W)
    out[variant] = {"exit": r["exit"], "caller_got": (r["stdout"] + r["stderr"]).strip(), "wall_ms": r["wall_ms"], "hash_before": before, "hash_after": hashes(),
                    "state_before": sb, "state_after": ba_state()}
    if variant == "baku_save_then_throw":  # what does the saved file hold?
        chk = batch(SCENE, os.path.join(SCRIPTS, "inspect_scene.py"), cwd=W)
        out[variant]["saved_file_objects_per_stock_blender"] = [l for l in chk["stdout"].splitlines() if l.startswith("COUNT")]
        out[variant]["saved_file_extra_objects"] = sum(1 for l in chk["stdout"].splitlines() if l.startswith('OBJ ["Extra'))
ba(SESSION, "session.shutdown")

# ---- Cost of rollback on the heavier scene (421k triangles) -------------------------------------------
cost = {"n": 7}
fresh("heavy")
w = Worker(SCENE, os.path.join(LOGS, "B_worker_heavy_process.log"), cwd=W)
assert ba(SESSION, "session.open", "--path", SCENE, cwd=W)["exit"] == 0
CKPT = os.path.join(W, "worker_checkpoint.blend")
rows = {k: [] for k in ("worker_fail_no_rollback", "worker_revert_mainfile", "worker_checkpoint_save", "worker_checkpoint_reopen",
                        "baku_fail_with_rollback", "baku_same_edits_success", "baku_snapshot_save", "baku_snapshot_restore", "worker_same_edits_success")}
ok_js = "for (let i = 0; i < 5; i++) { const ob = D.objects.new(`Tmp${i}`, D.meshes.new(`Tmp${i}`)); C.scene.collection.objects.link(ob); }\nfor (const n of D.objects.keys().filter(n => n.startsWith('Tmp'))) D.objects.remove(D.objects.get(n));\nreturn D.objects.length;"
ok_py = "import bpy\nfor i in range(5):\n    ob = bpy.data.objects.new(f'Tmp{i}', bpy.data.meshes.new(f'Tmp{i}'))\n    bpy.context.scene.collection.objects.link(ob)\nfor ob in [o for o in bpy.data.objects if o.name.startswith('Tmp')]:\n    bpy.data.objects.remove(ob)\nresult = len(bpy.data.objects)"
try:
    for i in range(cost["n"]):
        # worker: fail, then revert
        r = w.call_file(FAIL_PY, {"root": W}); rows["worker_fail_no_rollback"].append(r["wall_ms"])
        r = w.call("import bpy\nbpy.ops.wm.revert_mainfile()"); assert r["ok"], r; rows["worker_revert_mainfile"].append(r["wall_ms"])
        # worker: checkpoint, fail, reopen checkpoint, reopen the real file again so the next round starts clean
        r = w.call(f"import bpy\nbpy.ops.wm.save_as_mainfile(filepath={CKPT!r}, copy=True)"); assert r["ok"], r; rows["worker_checkpoint_save"].append(r["wall_ms"])
        w.call_file(FAIL_PY, {"root": W})
        r = w.call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={CKPT!r})"); assert r["ok"], r; rows["worker_checkpoint_reopen"].append(r["wall_ms"])
        assert w.call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={SCENE!r})")["ok"]
        r = w.call(ok_py); assert r["ok"], r; rows["worker_same_edits_success"].append(r["wall_ms"])
        # baku: fail (rolled back by default), a succeeding script of similar size, explicit snapshot save/restore
        r = ba(SESSION, "script", FAIL_JS, "--root", W, "--params", json.dumps({"root": W}), cwd=W); assert r["exit"] == 1; rows["baku_fail_with_rollback"].append(r["wall_ms"])
        r = ba(SESSION, "script", "--root", W, "-", cwd=W, stdin=ok_js); assert r["exit"] == 0, r; rows["baku_same_edits_success"].append(r["wall_ms"])
        r = ba(SESSION, "snapshot.save", "--name", "ck", cwd=W); assert r["exit"] == 0, r; rows["baku_snapshot_save"].append(r["wall_ms"])
        r = ba(SESSION, "snapshot.restore", "--name", "ck", cwd=W); assert r["exit"] == 0, r; rows["baku_snapshot_restore"].append(r["wall_ms"])
    cost["baku_state_after_last_fail"] = ba_state()
finally:
    w.close()
    ba(SESSION, "session.shutdown")
cost["wall_ms"] = {k: dict(stats(v), raw=v) for k, v in rows.items()}
out["rollback_cost_heavy_scene"] = cost

json.dump(out, open(os.path.join(LOGS, "B_summary.json"), "w"), indent=1)
print(json.dumps(out, indent=1))