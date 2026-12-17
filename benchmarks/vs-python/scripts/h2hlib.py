"""Shared harness helpers for the head-to-head. Host Python 3 (stdlib only)."""
import json, os, socket, struct, subprocess, sys, tempfile, threading, time, statistics

H = os.environ.get("H2H", "/tmp/h2h")
BLENDER = "/opt/homebrew/bin/blender"
SCRIPTS = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.dirname(SCRIPTS)
LOGS = os.path.join(OUT, "logs")
BA = f"{H}/bin/ba"
BA_ENV = dict(os.environ, PATH=f"{H}/bin:" + os.environ["PATH"], BAKU_RUNTIME_DIR=f"{H}/rt")


def run(cmd, env=None, cwd=None, timeout=3600, stdin=None):
    t0 = time.perf_counter()
    p = subprocess.run(cmd, env=env, cwd=cwd, capture_output=True, text=True, timeout=timeout, input=stdin)
    return {"cmd": cmd, "exit": p.returncode, "stdout": p.stdout, "stderr": p.stderr,
            "wall_ms": round((time.perf_counter() - t0) * 1000, 2)}


def batch(blend, script, args=(), exit_flag=True, cwd=None, rss=False):
    # --python-exit-code only applies to --python arguments that come after it on the command line.
    cmd = [BLENDER, "-b"] + ([blend] if blend else []) + (["--python-exit-code", "1"] if exit_flag else []) + ["--python", script]
    if args:
        cmd += ["--", *map(str, args)]
    if rss:
        cmd = ["/usr/bin/time", "-l"] + cmd
    r = run(cmd, cwd=cwd)
    if rss:
        for line in r["stderr"].splitlines():
            if "maximum resident set size" in line:
                r["peak_rss_mb"] = round(int(line.split()[0]) / 1048576, 1)
    return r


def ba(session, *args, cwd=None, stdin=None):
    return run([BA, "--session", session, *map(str, args)], env=BA_ENV, cwd=cwd, stdin=stdin)


class Worker:
    """Starts worker.py in a background Blender and keeps one socket open to it."""

    def __init__(self, blend, log, cwd=None):
        self.portfile = tempfile.mktemp(prefix="h2h-port-", dir=H)
        self.log = open(log, "w")
        t0 = time.perf_counter()
        cmd = [BLENDER, "-b"] + ([blend] if blend else []) + ["--python", os.path.join(SCRIPTS, "worker.py"), "--", "--portfile", self.portfile]
        self.proc = subprocess.Popen(cmd, stdout=self.log, stderr=subprocess.STDOUT, cwd=cwd)
        while not os.path.exists(self.portfile) or not open(self.portfile).read():
            if self.proc.poll() is not None:
                raise RuntimeError("worker died, see " + log)
            time.sleep(0.005)
        self.sock = socket.create_connection(("127.0.0.1", int(open(self.portfile).read())))
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.f = self.sock.makefile("rb")
        self.start_ms = round((time.perf_counter() - t0) * 1000, 2)
        self.pid = self.proc.pid

    def _rt(self, obj):
        data = json.dumps(obj).encode()
        self.sock.sendall(struct.pack(">I", len(data)) + data)
        n = struct.unpack(">I", self.f.read(4))[0]
        return json.loads(self.f.read(n))

    def call(self, code, params=None, name="<request>"):
        t0 = time.perf_counter()
        r = self._rt({"code": code, "params": params or {}, "name": name})
        r["wall_ms"] = round((time.perf_counter() - t0) * 1000, 2)
        return r

    def call_file(self, path, params=None):
        return self.call(open(path).read(), params, os.path.basename(path))

    def close(self):
        try:
            self._rt({"op": "shutdown"})
        except Exception:
            pass
        try:
            self.proc.wait(timeout=20)
        except Exception:
            self.proc.kill()
        self.log.close()
        if os.path.exists(self.portfile):
            os.remove(self.portfile)


class RssSampler:
    """Peak of summed RSS (MiB) over a set of pids, sampled with ps."""

    def __init__(self, pids_fn, interval=0.25):
        self.pids_fn, self.interval, self.peak, self._stop = pids_fn, interval, 0.0, threading.Event()
        self.t = threading.Thread(target=self._loop, daemon=True)

    def sample(self):
        pids = [str(p) for p in self.pids_fn() if p]
        if not pids:
            return 0.0
        out = subprocess.run(["ps", "-o", "rss=", "-p", ",".join(pids)], capture_output=True, text=True).stdout
        mb = sum(int(x) for x in out.split()) / 1024
        self.peak = max(self.peak, mb)
        return mb

    def _loop(self):
        while not self._stop.is_set():
            self.sample()
            self._stop.wait(self.interval)

    def __enter__(self):
        self.t.start()
        return self

    def __exit__(self, *a):
        self._stop.set()
        self.t.join()
        self.sample()


def pct(xs, p):
    xs = sorted(xs)
    if not xs:
        return None
    k = (len(xs) - 1) * p / 100
    lo, hi = int(k), min(int(k) + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (k - lo)


def stats(xs):
    return {"n": len(xs), "median": round(statistics.median(xs), 1), "p95": round(pct(xs, 95), 1),
            "min": round(min(xs), 1), "max": round(max(xs), 1)} if xs else {"n": 0}


def sha256(path):
    import hashlib
    try:
        return hashlib.sha256(open(path, "rb").read()).hexdigest()
    except FileNotFoundError:
        return "MISSING"


def log(name, text):
    with open(os.path.join(LOGS, name), "w") as f:
        f.write(text)