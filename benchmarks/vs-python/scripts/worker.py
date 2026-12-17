"""Warm Blender worker (stands in for the headless "Blender MCP add-on" pattern).

    blender -b [scene.blend] --python worker.py -- --portfile /path/to/portfile [--port N]

Listens on 127.0.0.1. Each message is a 4-byte big-endian length followed by UTF-8 JSON.
Request  {"code": str, "params": {...}?, "name": str?}  -> exec against the live scene in a
         namespace that persists between requests (bpy, params; set `result` to return JSON).
Reply    {"ok": bool, "stdout": str, "result": any, "error": traceback or null, "elapsed_ms": float}
Request  {"op": "shutdown"} stops the process.
"""
import bpy, sys, json, socket, struct, io, time, traceback, contextlib, argparse


def recv_exact(conn, n):
    buf = b""
    while len(buf) < n:
        chunk = conn.recv(n - len(buf))
        if not chunk:
            return None
        buf += chunk
    return buf


def send(conn, obj):
    data = json.dumps(obj, default=repr).encode("utf-8")
    conn.sendall(struct.pack(">I", len(data)) + data)


def handle(req, ns):
    out = io.StringIO()
    err = None
    ns["params"] = req.get("params") or {}
    ns.pop("result", None)
    t0 = time.perf_counter()
    try:
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            exec(compile(req["code"], req.get("name", "<request>"), "exec"), ns)
    except BaseException:  # SystemExit and KeyboardInterrupt must not kill the worker
        err = traceback.format_exc()
    return {"ok": err is None, "stdout": out.getvalue(), "result": ns.get("result"),
            "error": err, "elapsed_ms": round((time.perf_counter() - t0) * 1000, 3)}


def serve(port, portfile):
    ns = {"__name__": "__worker__", "bpy": bpy}
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", port))
    srv.listen(4)
    with open(portfile, "w") as f:
        f.write(str(srv.getsockname()[1]))
    while True:
        conn, _ = srv.accept()
        with conn:
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            while True:
                head = recv_exact(conn, 4)
                if head is None:
                    break
                req = json.loads(recv_exact(conn, struct.unpack(">I", head)[0]))
                if req.get("op") == "shutdown":
                    send(conn, {"ok": True})
                    return
                send(conn, handle(req, ns))


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=0)
    ap.add_argument("--portfile", required=True)
    args = ap.parse_args(sys.argv[sys.argv.index("--") + 1:])
    serve(args.port, args.portfile)