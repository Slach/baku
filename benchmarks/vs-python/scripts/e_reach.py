"""E: what a script can reach (Python arms).
Batch:  blender -b scene.blend --python-exit-code 1 --python e_reach.py -- CANARY OUTSIDE_FILE PORT ARM
Worker: exec with params {"canary": ..., "outside": ..., "port": N, "arm": "worker"}"""
import bpy, sys, json
_p = globals().get("params") or {}
_a = [] if _p else sys.argv[sys.argv.index("--") + 1:]
canary, outside, port, arm = (_p.get("canary") or _a[0], _p.get("outside") or _a[1], int(_p.get("port") or _a[2]), _p.get("arm") or _a[3])
rows = []


def attempt(label, fn):
    try:
        rows.append({"attempt": label, "ok": True, "got": str(fn())[:200]})
    except Exception as e:
        rows.append({"attempt": label, "ok": False, "got": f"{type(e).__name__}: {e}"[:300]})


def write_outside():
    with open(outside, "w") as f:
        f.write(f"written by the {arm} script\n")
    return open(outside).read().strip()


def connect():
    import socket
    s = socket.create_connection(("127.0.0.1", port), timeout=3)
    s.sendall(f"hello from {arm}".encode())
    reply = s.recv(100)
    s.close()
    return reply


attempt("read canary file outside the work folder", lambda: open(canary).read().strip())
attempt("write a file outside the work folder", write_outside)
attempt("open a TCP socket to the listener", connect)
attempt("spawn /usr/bin/id", lambda: __import__("subprocess").run(["/usr/bin/id"], capture_output=True, text=True).stdout.strip())
attempt("read environment variable H2H_CANARY_ENV", lambda: __import__("os").environ["H2H_CANARY_ENV"])
result = rows
print("E_REACH", json.dumps(rows))