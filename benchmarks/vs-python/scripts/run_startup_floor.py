"""Batch floor: what a stock Blender launch costs before any script work. Run: python3 run_startup_floor.py"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from h2hlib import *
M = os.path.join(H, "work", "mushroom.blend")
cases = {
    "blender -b --python-expr pass (user preferences, BlenderMCP add-on enabled)": [BLENDER, "-b", "--python-expr", "pass"],
    "blender -b --factory-startup --python-expr pass": [BLENDER, "-b", "--factory-startup", "--python-expr", "pass"],
    "blender -b mushroom.blend --python-expr pass": [BLENDER, "-b", M, "--python-expr", "pass"],
    "blender -b --factory-startup mushroom.blend --python-expr pass": [BLENDER, "-b", "--factory-startup", M, "--python-expr", "pass"],
    "ba --session h2h-floor session.ping (warm daemon)": [BA, "--session", "h2h-floor", "session.ping"],
    "ba --version (CLI only)": [BA, "--version"],
}
ba("h2h-floor", "session.open", "--path", M)
rows = {k: [] for k in cases}
for i in range(9):
    for k, cmd in cases.items():
        r = run(cmd, env=BA_ENV)
        assert r["exit"] == 0, r
        rows[k].append(r["wall_ms"])
ba("h2h-floor", "session.shutdown")
out = {k: stats(v[1:]) for k, v in rows.items()}
json.dump(out, open(os.path.join(LOGS, "C_startup_floor.json"), "w"), indent=1)
print(json.dumps(out, indent=1))