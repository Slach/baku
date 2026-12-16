"""P-UI-6: drive a separate agent and verify actual window pixels on macOS."""
import json
from pathlib import Path
import subprocess
import tempfile
import time
import uuid
import os
import shlex
from session_link import ssh

import numpy as np
from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
HOST = os.environ.get("BAKU_TEST_HOST", "")
SESSION = "ui-test-" + uuid.uuid4().hex[:12]


def ba(*args, code=None):
    command = ["ba", "--session", SESSION, *args]
    if HOST:
        command = ssh(HOST)+['export PATH="$HOME/.local/bin:$PATH"; '+shlex.join(command)]
    subprocess.run(command, input=code,
                   text=True, check=True, stdout=subprocess.DEVNULL, timeout=30)


def wait_for(viewer, home, predicate):
    deadline = time.monotonic()+15
    state = {}
    while time.monotonic() < deadline and viewer.poll() is None:
        path = home/"ui-context.json"
        if path.exists():
            state = json.loads(path.read_text())
            if predicate(state):
                return state
        time.sleep(.01)
    raise AssertionError(state)


def picture(home, window):
    # WindowServer capture; crop away all controls, log text and outliner.
    path = home/"frame.png"
    subprocess.run(["screencapture", "-x", "-o", "-l", window, path], check=True)
    with Image.open(path) as im:
        return np.asarray(im.convert("RGB").resize((1440, 900)), dtype=float)[145:760, 50:1030]


def exercise(home, viewer):
    state = wait_for(viewer, home, lambda s: s["scene_objects"] == ["Anchor"])
    assert state["host"] == (HOST or "local") and state["connection"] == "live"
    assert state["session"] == SESSION and state["shading_mode"] == "clay"
    lookup = """
    import CoreGraphics
    import Foundation
    for w in CGWindowListCopyWindowInfo(.optionOnScreenOnly, 0) as! [[String:Any]] {
        if w["kCGWindowOwnerPID"] as? Int == %d && w["kCGWindowLayer"] as? Int == 0 {
            print(w["kCGWindowNumber"]!); break
        }
    }
    """ % viewer.pid
    window = subprocess.check_output(["swift", "-e", lookup], text=True).strip()
    assert window, "No native viewer window"
    before = picture(home, window)
    for name, code, low, high in [
        ("add", "bpy.ops.mesh.primitive_uv_sphere_add({radius:.38,location:[1.55,-.65,0]});C.object.name='Delta'", -1, 1.93),
        ("move", "D.objects.get('Delta').location=[-1.55,-.65,0]", -1.93, 1),
        ("delete", "D.objects.remove(D.objects.get('Delta'),{do_unlink:true})", -1, 1),
    ]:
        start = time.monotonic()
        ba("script", "-", code=code)
        committed = time.monotonic()
        old = state["scene_version"]
        state = wait_for(viewer, home, lambda s: s["scene_version"] > old)
        synced = time.monotonic()
        assert ("Delta" in state["scene_objects"]) == (name != "delete")
        assert np.allclose(np.array(state["scene_bounds"])[[0, 3]], [low, high], atol=.002)
        assert state["event"] in ("scene_delta", "scene_lint")
        after = picture(home, window)
        changed = np.abs(before - after).max(2) > 20
        left, right = changed[:, :440].sum(), changed[:, 540:].sum()
        assert (left > 500) == (name != "add"), (name, left, right)
        assert (right > 500) == (name != "delete"), (name, left, right)
        print(f"{name}: {1000*(synced-start):.0f}ms from invocation, "
              f"{1000*(synced-committed):.0f}ms from ba return; {changed.sum()} viewport pixels")
        before = after


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT/"target") as tmp:
        ba("session.reset", "--width", "1200", "--height", "800")
        try:
            ba("script", "-", code="bpy.ops.mesh.primitive_cube_add(); C.object.name='Anchor'")
            viewer = subprocess.Popen(["target/baku-ui", "--session", SESSION, "--host", HOST, "--home", tmp], cwd=ROOT)
            try:
                exercise(Path(tmp), viewer)
                if HOST:
                    # A missing daemon must not be silently restarted by the viewer.
                    home = Path(tmp)
                    ba("session.shutdown")
                    wait_for(viewer, home, lambda s: s["connection"] == "offline")
                    ba("session.reset")
                    ba("script", "-", code="bpy.ops.mesh.primitive_cube_add(); C.object.name='Recovered'")
                    wait_for(viewer, home, lambda s: s["connection"] == "live" and "Recovered" in s["scene_objects"])
                    print("Remote reconnect: offline -> live on the replacement daemon")
            finally:
                viewer.terminate()
                viewer.wait(timeout=10)
        finally:
            ba("session.shutdown")
