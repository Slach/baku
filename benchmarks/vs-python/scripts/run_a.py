"""Experiment A: the same write mistakes in each arm. Run: python3 run_a.py"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *

W = os.path.join(H, "work", "a")
os.makedirs(W, exist_ok=True)
SCENE = os.path.join(W, "a_scene.blend")
CASES = os.path.join(SCRIPTS, "a_cases")
SESSION = "h2h-a"

r = batch(None, os.path.join(SCRIPTS, "a_setup.py"), [W])
log("A_00_setup.log", f"exit {r['exit']}\n{r['stdout']}\n{r['stderr']}")
assert r["exit"] == 0, r["stdout"][-2000:]

def strip_banner(text):
    keep = [l for l in text.splitlines() if not (l.startswith("Blender 5.") or l.startswith("BlenderMCP") or "| Read blend" in l or l.strip() in ("", "Blender quit"))]
    return "\n".join(keep)

names = sorted(json.load(open(os.path.join(CASES, "cases.json"))))
summary = {}
worker = Worker(SCENE, os.path.join(LOGS, "A_worker_process.log"), cwd=W)
reopen = f"import bpy\nbpy.ops.wm.open_mainfile(filepath={SCENE!r})"
readback_py = open(os.path.join(SCRIPTS, "a_readback.py")).read()
try:
    for name in names:
        row = {}
        # Arm 1: batch
        b = batch(SCENE, os.path.join(CASES, name + ".py"), cwd=W)
        row["batch"] = {"exit": b["exit"], "output": strip_banner(b["stdout"] + b["stderr"])}
        b0 = batch(SCENE, os.path.join(CASES, name + ".py"), exit_flag=False, cwd=W)
        row["batch_no_exit_flag"] = {"exit": b0["exit"]}
        # Arm 2: warm worker (scene reopened first so cases do not contaminate each other)
        assert worker.call(reopen)["ok"]
        w = worker.call_file(os.path.join(CASES, name + ".py"))
        rb = worker.call(readback_py)
        row["worker"] = {"exit": 0 if w["ok"] else 1, "ok": w["ok"], "stdout": w["stdout"], "error": w["error"], "readback": rb["result"]}
        # Arm 3: Baku
        o = ba(SESSION, "session.open", "--path", SCENE, cwd=W)
        assert o["exit"] == 0, o
        k = ba(SESSION, "script", os.path.join(CASES, name + ".js"), "--root", W, cwd=W)
        krb = ba(SESSION, "script", os.path.join(SCRIPTS, "a_readback.js"), "--root", W, cwd=W)
        row["baku"] = {"exit": k["exit"], "stdout": k["stdout"], "stderr": k["stderr"],
                       "readback": json.loads(krb["stdout"]).get("result") if krb["exit"] == 0 else krb}
        summary[name] = row
        log(f"A_{name}.log", "\n".join([
            f"=== batch: blender -b a_scene.blend --python-exit-code 1 --python a_cases/{name}.py",
            f"exit code: {row['batch']['exit']}   (without --python-exit-code: {row['batch_no_exit_flag']['exit']})",
            row["batch"]["output"], "",
            f"=== warm worker: exec a_cases/{name}.py",
            f"ok: {w['ok']}", "stdout:", w["stdout"], "error:", str(w["error"]), "readback: " + json.dumps(rb["result"]), "",
            f"=== baku: ba --session {SESSION} script a_cases/{name}.js --root {W}",
            f"exit code: {k['exit']}", "stdout:", k["stdout"], "stderr:", k["stderr"], "readback: " + json.dumps(row["baku"]["readback"]),
        ]))
        print(name, "batch", row["batch"]["exit"], "worker", row["worker"]["exit"], "baku", k["exit"])
finally:
    worker.close()
    ba(SESSION, "session.shutdown")
json.dump(summary, open(os.path.join(LOGS, "A_summary.json"), "w"), indent=1)