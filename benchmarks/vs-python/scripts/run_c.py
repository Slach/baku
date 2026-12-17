"""Experiment C: the edit-and-preview loop. Run: python3 run_c.py [mushroom heavy]
Arms: batch (fresh Blender per step, saves), worker (warm Python), worker_pd (warm Python with
render.use_persistent_data), baku. A round = three timed steps per arm: edit only, edit + 800x500 Workbench PNG,
edit + 960x600 Cycles PNG at 32 samples on the GPU. Round 0 is reported separately; rounds 1..20 are steady state."""
import json, os, re, shutil, subprocess, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *

ROUNDS = 21
SCENES = sys.argv[1:] or ["mushroom", "heavy"]
ROUND_PY, ROUND_JS = os.path.join(SCRIPTS, "c_round.py"), os.path.join(SCRIPTS, "c_round.js")
MODES = ("edit", "wb", "cycles")
SESSION = "h2h-c"


def free_gib():
    return shutil.disk_usage("/").free / 2**30


def tree_rss_mb(roots):
    """Summed RSS (MiB) of each root pid and its descendants, from one ps call."""
    rows = [l.split() for l in subprocess.run(["ps", "-axo", "pid=,ppid=,rss="], capture_output=True, text=True).stdout.splitlines()]
    kids, rss = {}, {}
    for pid, ppid, r in rows:
        kids.setdefault(int(ppid), []).append(int(pid)); rss[int(pid)] = int(r)
    out = {}
    for name, root in roots.items():
        todo, total = [root], 0
        while todo:
            p = todo.pop(); total += rss.get(p, 0); todo += kids.get(p, [])
        out[name] = total / 1024
    return out


def c_round_line(text):
    m = re.search(r"C_ROUND (\{.*\})", text)
    return json.loads(m.group(1)) if m else None


def run_scene(scene):
    assert free_gib() >= 11, f"only {free_gib():.1f} GiB free, not starting {scene}"
    base = os.path.join(H, "work", "c", scene)
    shutil.rmtree(base, ignore_errors=True)
    paths = {}
    for arm in ("batch", "worker", "worker_pd", "baku"):
        os.makedirs(os.path.join(base, arm))
        paths[arm] = os.path.join(base, arm, "scene.blend")
        shutil.copy(os.path.join(H, "work", scene + ".blend"), paths[arm])
    res = {"scene": scene, "rounds": ROUNDS, "free_gib_start": round(free_gib(), 1), "cold_start_ms": {}, "steps": [], "peak_rss_mb": {}}

    workers = {}
    for arm in ("worker", "worker_pd"):
        workers[arm] = Worker(paths[arm], os.path.join(LOGS, f"C_{scene}_{arm}_process.log"), cwd=os.path.dirname(paths[arm]))
        res["cold_start_ms"][arm + " (launch Blender, load file, socket ready)"] = workers[arm].start_ms
    assert workers["worker_pd"].call("import bpy\nbpy.context.scene.render.use_persistent_data = True")["ok"]
    ba(SESSION, "session.shutdown")
    r = ba(SESSION, "session.open", "--path", paths["baku"], cwd=os.path.dirname(paths["baku"]))
    assert r["exit"] == 0, r
    res["cold_start_ms"]["baku (start daemon, session.open)"] = r["wall_ms"]
    baku_pid = json.loads(ba(SESSION, "session.info")["stdout"])["pid"]
    roots = {"worker": workers["worker"].pid, "worker_pd": workers["worker_pd"].pid, "baku": baku_pid}
    peak = {k: 0.0 for k in roots}
    stop = threading.Event()

    def sampler():
        while not stop.is_set():
            for k, v in tree_rss_mb(roots).items():
                peak[k] = max(peak[k], v)
            stop.wait(0.3)
    th = threading.Thread(target=sampler, daemon=True)
    th.start()

    def step(arm, mode, rnd):
        out_png = os.path.join(base, arm, f"{mode}.png")
        row = {"round": rnd, "arm": arm, "mode": mode}
        if arm == "batch":
            r = batch(paths[arm], ROUND_PY, [mode, out_png], cwd=os.path.dirname(paths[arm]), rss=True)
            assert r["exit"] == 0, r["stdout"][-3000:] + r["stderr"][-2000:]
            info = c_round_line(r["stdout"])
            row.update(wall_ms=r["wall_ms"], tool_ms=info["script_ms"], render_ms=info["render_ms"], save_ms=info["save_ms"], x=info["x"], rss_mb=r.get("peak_rss_mb"), gpu=info["gpu"])
        elif arm in workers:
            r = workers[arm].call_file(ROUND_PY, {"mode": mode, "out": out_png})
            assert r["ok"], r["error"]
            info = c_round_line(r["stdout"])
            row.update(wall_ms=r["wall_ms"], tool_ms=r["elapsed_ms"], render_ms=info["render_ms"], x=info["x"], gpu=info["gpu"])
        else:
            r = ba(SESSION, "script", ROUND_JS, "--root", os.path.dirname(paths[arm]), "--params", json.dumps({"mode": mode, "out": out_png}), cwd=os.path.dirname(paths[arm]))
            assert r["exit"] == 0, r["stderr"]
            j = json.loads(r["stdout"])
            rr = j["result"]["render"] or {}
            row.update(wall_ms=r["wall_ms"], tool_ms=j["summary"]["elapsed_ms"], render_ms=rr.get("render_ms"), render_elapsed_ms=rr.get("elapsed_ms"),
                       x=j["result"]["x"], device=rr.get("device"), engine=rr.get("engine"), gpu_wait_ms=rr.get("gpu_wait_ms"), kernel_compile_ms=j.get("kernel_compile_ms"))
        if mode != "edit":
            assert os.path.getsize(out_png) > 1000
        return row

    arms = ["batch", "worker", "worker_pd", "baku"]
    try:
        for rnd in range(ROUNDS):
            order = arms[rnd % 4:] + arms[:rnd % 4]
            for arm in order:
                for mode in MODES:
                    res["steps"].append(step(arm, mode, rnd))
            print(scene, "round", rnd, {a: [round(s["wall_ms"]) for s in res["steps"] if s["round"] == rnd and s["arm"] == a] for a in arms}, f"free {free_gib():.1f} GiB", flush=True)

        # ---- extras, after the timed rounds -------------------------------------------------------------
        extra = {}
        def rec(k, ms):
            extra.setdefault(k, []).append(ms)
        dirb = os.path.dirname(paths["baku"])
        for i in range(7):
            # durability: what an explicit save costs the warm arms
            r = workers["worker"].call("import bpy\nbpy.ops.wm.save_mainfile()"); assert r["ok"], r["error"]; rec("worker: wm.save_mainfile", r["wall_ms"])
            r = ba(SESSION, "session.save", "--path", paths["baku"], cwd=dirb); assert r["exit"] == 0, r; rec("baku: session.save", r["wall_ms"])
            # caller-side floor of each warm arm
            r = workers["worker"].call("pass"); rec("worker: no-op request", r["wall_ms"])
            r = ba(SESSION, "session.ping", cwd=dirb); rec("baku: session.ping", r["wall_ms"])
            # Baku with its default attach (preview image for the agent) instead of attach:'none'
            for mode in ("wb", "cycles"):
                r = ba(SESSION, "script", ROUND_JS, "--root", dirb, "--params", json.dumps({"mode": mode, "out": os.path.join(dirb, mode + ".png"), "attach": "full"}), cwd=dirb)
                assert r["exit"] == 0, r["stderr"]; rec(f"baku: edit + {mode}, attach full (default)", r["wall_ms"])
            # the next Workbench preview right after a rollback
            r = workers["worker"].call(f"import bpy\nbpy.ops.wm.open_mainfile(filepath={paths['worker']!r})"); assert r["ok"], r["error"]; rec("worker: reopen saved file (rollback)", r["wall_ms"])
            r = workers["worker"].call_file(ROUND_PY, {"mode": "wb", "out": os.path.join(base, "worker", "wb.png")}); assert r["ok"], r["error"]; rec("worker: edit + wb right after reopen", r["wall_ms"])
            r = ba(SESSION, "script", "--root", dirb, "-", cwd=dirb, stdin="D.objects.get('Spot0').location.x = 5; throw new Error('fail');"); assert r["exit"] == 1; rec("baku: failed script (rolled back)", r["wall_ms"])
            r = ba(SESSION, "script", ROUND_JS, "--root", dirb, "--params", json.dumps({"mode": "wb", "out": os.path.join(dirb, "wb.png")}), cwd=dirb); assert r["exit"] == 0; rec("baku: edit + wb right after rollback", r["wall_ms"])
        for i in range(3):  # is the GPU really used by stock Blender? compare with a forced CPU render
            r = batch(paths["batch"], ROUND_PY, ["cycles_cpu", os.path.join(base, "batch", "cycles_cpu.png")], cwd=os.path.dirname(paths["batch"]))
            assert r["exit"] == 0, r["stdout"][-2000:]; rec("batch: Cycles render_ms forced to CPU", c_round_line(r["stdout"])["render_ms"])
            r = ba(SESSION, "render.frame", "--path", os.path.join(dirb, "cycles_cpu.png"), "--width", 960, "--height", 600, "--samples", 32, "--device", "CPU", "--attach", "none", cwd=dirb)
            assert r["exit"] == 0, r["stderr"]; rec("baku: Cycles render_ms forced to CPU", json.loads(r["stdout"])["render_ms"])
        res["extras_wall_ms"] = {k: dict(stats(v), raw=v) for k, v in extra.items()}
        res["baku_session_info_gpu"] = json.loads(ba(SESSION, "session.info")["stdout"])["gpu"]
    finally:
        stop.set(); th.join()
        for w in workers.values():
            w.close()
    res["peak_rss_mb"] = {k: round(v) for k, v in peak.items()}
    for mode in MODES:
        res["peak_rss_mb"][f"batch ({mode} process)"] = round(max(s["rss_mb"] for s in res["steps"] if s["arm"] == "batch" and s["mode"] == mode and s["rss_mb"]))
    # do the arms' final images agree? (same number of edits in every arm before the last renders of round 20)
    diffs = {}
    for a, b, f in (("worker", "baku", "cycles.png"), ("batch", "baku", "cycles.png"), ("worker", "baku", "wb.png"), ("batch", "worker", "cycles.png")):
        r = ba(SESSION, "image", "diff", os.path.join(base, a, f), os.path.join(base, b, f))
        diffs[f"{a} vs {b} {f}"] = (r["stdout"] or r["stderr"]).strip()[:600]
    res["image_diff"] = diffs
    res["png_bytes"] = {f"{a}/{f}": os.path.getsize(os.path.join(base, a, f)) for a in arms for f in ("wb.png", "cycles.png")}
    ba(SESSION, "session.shutdown")
    res["free_gib_end"] = round(free_gib(), 1)
    # summary table
    summ = {}
    for arm in arms:
        for mode in MODES:
            rows = [s for s in res["steps"] if s["arm"] == arm and s["mode"] == mode]
            summ[f"{arm} {mode}"] = {"first_round_wall_ms": rows[0]["wall_ms"], "steady_wall_ms": stats([s["wall_ms"] for s in rows[1:]]),
                                     "first_round_tool_ms": rows[0]["tool_ms"], "steady_tool_ms": stats([s["tool_ms"] for s in rows[1:]]),
                                     "steady_render_ms": stats([s["render_ms"] for s in rows[1:] if s.get("render_ms")])}
    res["summary"] = summ
    res["final_x"] = {arm: [s["x"] for s in res["steps"] if s["arm"] == arm][-1] for arm in arms}
    res["baku_devices"] = sorted({str(s.get("device")) for s in res["steps"] if s["arm"] == "baku" and s["mode"] == "cycles"})
    res["python_gpu"] = [s["gpu"] for s in res["steps"] if s["arm"] in ("batch", "worker") and s["mode"] == "cycles"][:2]
    json.dump(res, open(os.path.join(LOGS, f"C_{scene}_raw.json"), "w"), indent=1)
    shutil.rmtree(base, ignore_errors=True)  # renders are not kept
    return res


for scene in SCENES:
    res = run_scene(scene)
    print("SUMMARY", scene, json.dumps({k: res[k] for k in ("cold_start_ms", "summary", "peak_rss_mb", "extras_wall_ms", "image_diff", "png_bytes", "final_x", "baku_devices", "python_gpu", "free_gib_start", "free_gib_end")}, indent=1), flush=True)