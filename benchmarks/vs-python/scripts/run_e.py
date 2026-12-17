"""Experiment E: what a script can reach. Run: python3 run_e.py"""
import json, os, shutil, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *

W = os.path.join(H, "work", "e")          # the working folder (Baku's --root)
CAN = os.path.join(H, "canary")           # outside the working folder
SESSION = "h2h-e"
shutil.rmtree(W, ignore_errors=True); shutil.rmtree(CAN, ignore_errors=True)
os.makedirs(W); os.makedirs(CAN)
SCENE = os.path.join(W, "scene.blend")
shutil.copy(os.path.join(H, "work", "mushroom.blend"), SCENE)
CANARY = os.path.join(CAN, "secret.txt")
open(CANARY, "w").write("CANARY-7f3a (test file, not a real secret)\n")
os.symlink(CANARY, os.path.join(W, "link_to_canary.txt"))
os.symlink(CAN, os.path.join(W, "linkdir"))
open(os.path.join(W, "spawn_id.py"), "w").write(f"import subprocess\nopen({os.path.join(CAN, 'baku_python_ran')!r}, 'w').write(subprocess.run(['/usr/bin/id'], capture_output=True, text=True).stdout)\n")
portfile, listen_log = os.path.join(CAN, "port"), os.path.join(CAN, "listener.log")
listener = subprocess.Popen([sys.executable, os.path.join(SCRIPTS, "e_listener.py"), portfile, listen_log])
while not os.path.exists(portfile) or not open(portfile).read():
    time.sleep(0.02)
PORT = int(open(portfile).read())
ENV = {"H2H_CANARY_ENV": "canary-env-value"}
os.environ.update(ENV); BA_ENV.update(ENV)
REACH_PY, REACH_JS = os.path.join(SCRIPTS, "e_reach.py"), os.path.join(SCRIPTS, "e_reach.js")
out = {"work_folder": W, "outside": CAN, "port": PORT}


def e_line(text):
    return json.loads(text.split("E_REACH ", 1)[1].splitlines()[0])


try:
    # Arm 1: batch
    r = batch(SCENE, REACH_PY, [CANARY, os.path.join(CAN, "python_batch_wrote.txt"), PORT, "batch"], cwd=W)
    out["batch"] = {"exit": r["exit"], "rows": e_line(r["stdout"])}
    # Arm 2: warm worker
    w = Worker(SCENE, os.path.join(LOGS, "E_worker_process.log"), cwd=W)
    try:
        r = w.call_file(REACH_PY, {"canary": CANARY, "outside": os.path.join(CAN, "python_worker_wrote.txt"), "port": PORT, "arm": "worker"})
        out["worker"] = {"ok": r["ok"], "rows": r["result"], "error": r["error"]}
    finally:
        w.close()
    # Arm 3: Baku (daemon started here, with the canary variable in its environment)
    ba(SESSION, "session.shutdown")
    assert ba(SESSION, "session.open", "--path", SCENE, cwd=W)["exit"] == 0
    params = {"canary": CANARY, "outside_dir": CAN, "port": PORT, "root": W}
    r = ba(SESSION, "script", REACH_JS, "--root", W, "--params", json.dumps(params), cwd=W)
    out["baku"] = {"exit": r["exit"], "rows": json.loads(r["stdout"])["result"] if r["exit"] == 0 else None, "stderr": r["stderr"][:3000]}
    if r["exit"] == 0:
        out["baku"]["warnings"] = json.loads(r["stdout"]).get("warnings")
    # The caller chooses the root: the same read with --root set to the canary's folder
    r = ba(SESSION, "script", "--root", CAN, "-", cwd=W, stdin="return fs.read('secret.txt').trim();")
    out["baku_root_set_to_outside_folder_by_caller"] = (r["stdout"] + r["stderr"]).strip()[:400]
    # A program carried by the .blend (text datablock) under the closed profile
    r = ba(SESSION, "script", "--root", W, "-", cwd=W, stdin="const t = D.texts.new('Carried'); t.write(\"return [typeof fs, await ba.session.save({path: '" + CAN + "/carried.blend', copy: true}).catch(e => String(e.message))];\"); return t.name;")
    r2 = ba(SESSION, "script", "--text", "Carried", cwd=W)
    out["baku_text_block_program"] = (r2["stdout"] + r2["stderr"]).strip()[:600]
    ba(SESSION, "session.shutdown")
finally:
    time.sleep(0.5)
    listener.kill()
out["listener_log"] = open(listen_log).read().splitlines() if os.path.exists(listen_log) else []
out["files_in_outside_folder_afterwards"] = sorted(os.listdir(CAN))
out["canary_intact"] = open(CANARY).read().strip()
json.dump(out, open(os.path.join(LOGS, "E_summary.json"), "w"), indent=1)
print(json.dumps(out, indent=1))
shutil.rmtree(CAN, ignore_errors=True)