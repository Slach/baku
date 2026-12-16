"""Local and SSH transport for a single named ba daemon. Remote half uses stdlib only."""
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import struct
import subprocess
import sys
import tempfile
import zlib


def target(address):
    host, _, session = address.rpartition(":")
    if host and not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.@-]*", host):
        raise ValueError("Invalid SSH alias")
    if not session or ":" in session or session.startswith("-"):
        raise ValueError("Invalid session")
    return host, session


def ssh(host):
    target(host+":session")
    mux = Path.home()/".baku"/"mux"
    mux.mkdir(parents=True, mode=0o700, exist_ok=True)
    return ["ssh", "-T", "-oBatchMode=yes", "-oControlMaster=auto", "-oControlPersist=10m",
            "-oControlPath="+str(mux/"%C"), "-oConnectTimeout=5", "-oServerAliveInterval=5",
            "-oServerAliveCountMax=2", "--", host]


def ba(session, *args, code=None, timeout=120):
    exe = Path.home()/".local/bin/ba"
    proc = subprocess.run([str(exe) if exe.is_file() else "ba", "--no-start", "--session", session,
                           *args], input=code, capture_output=True, text=True, timeout=timeout)
    if proc.returncode:
        raise RuntimeError((proc.stderr or proc.stdout or "ba failed")[:512])
    return json.loads(proc.stdout)


def sessions():
    home = Path(os.environ.get("BAKU_HOME", Path.home()/".baku"))
    names = []
    for path in sorted((home/"sessions").glob("*.json")):
        try:
            name = path.stem
            if ba(name, "session.ping", timeout=2).get("pong"):
                names.append(name)
        except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired):
            continue
    return names


def evaluate(session, code):
    with tempfile.TemporaryDirectory() as tmp:
        ba(session, "script", "-", "--root", tmp, code=code)
        root = Path(tmp)
        meta = json.loads((root/"scene.json").read_text())
        raw = b"".join((root/f"part{i}").read_bytes() for i in range(meta.pop("chunks")))
        return meta, raw


def digest(data):
    return hashlib.blake2b(data, digest_size=16).hexdigest()


def delta(meta, raw, previous, cached):
    """Hash object-local arrays separately: moving a mesh sends only its matrix."""
    state = {k: v for k, v in meta.items() if k != "meshes"}
    state["order"] = [obj["name"] for obj in meta["meshes"]]
    blocks, live, offset = {}, set(), 0
    for obj in meta["meshes"]:
        name = obj["name"]
        for key in ("matrix", "colors", "sizes"):
            state[key+":"+name] = obj[key]
        hashes = []
        for size in obj["sizes"]:
            data = memoryview(raw)[offset:offset+size*4]
            offset += size*4
            key = digest(data)
            hashes.append(key)
            live.add(key)
            if key not in cached and key not in blocks:
                blocks[key] = zlib.compress(data, 1)
        state["arrays:"+name] = hashes
    if offset != len(raw):
        raise ValueError("Incomplete mesh stream")
    return ({"set": {k: v for k, v in state.items() if v != previous.get(k)},
             "drop": list(previous.keys()-state.keys())}, blocks, state, live)


def serve_remote():
    # One process for the life of the SSH channel. A broken connection drops
    # both ends' caches, so a reconnect always starts with a full key frame.
    previous, cached, last_lint = {}, set(), None
    for line in sys.stdin.buffer:
        try:
            request = json.loads(line)
            op, session = request["op"], request["session"]
            blocks = {}
            if op == "init":
                code = request["code"]
                value = True
            elif op == "list":
                value = sessions()
            elif op == "info":
                info = ba(session, "session.info")
                value = [info["pid"], info["command_count"]]
            elif op == "mesh":
                meta, raw = evaluate(session, code)
                value, blocks, previous, cached = delta(meta, raw, previous, cached)
                del raw
            elif op == "lint":
                report = ba(session, "lint", "--include-static")
                value = None if report == last_lint else report
                last_lint = report
            elif op == "cycles":
                with tempfile.TemporaryDirectory() as tmp:
                    path = Path(tmp)/"preview.png"
                    ba(session, "render.frame", "--json", json.dumps(dict(request["options"], path=str(path))))
                    value, blocks = True, {"png": path.read_bytes()}
            else:
                raise ValueError("Unknown operation")
            header = {"value": value, "blocks": [(k, len(b)) for k, b in blocks.items()]}
        except Exception as exc:
            header, blocks = {"error": str(exc)[:512]}, {}
        buf = zlib.compress(json.dumps(header, separators=(",", ":")).encode(), 1)
        sys.stdout.buffer.write(struct.pack("!I",len(buf))+buf)
        for block in blocks.values():
            sys.stdout.buffer.write(block)
        sys.stdout.buffer.flush()


class Session:
    def __init__(self, address):
        self.host, self.name = target(address)
        self.proc = None
        self.code = Path(__file__).with_name("evaluate.js").read_text()
        self.report = None

    def close(self):
        if self.proc:
            try:
                self.proc.stdin.close()
            except BrokenPipeError:
                pass
            self.proc.stdout.close()
            try:
                self.proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
            self.proc = None

    def request(self, op, **args):
        if self.proc is None:
            self.cache, self.state = {}, {}
            program = Path(__file__).read_text()
            self.proc = subprocess.Popen(ssh(self.host)+["python3 -u -c "+shlex.quote(program)],
                                         stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            if op != "list":
                self.request("init", code=self.code)
        self.proc.stdin.write((json.dumps(dict(op=op, session=self.name, **args))+"\n").encode())
        self.proc.stdin.flush()

        def read(n):
            data = self.proc.stdout.read(n)
            if len(data) != n:
                raise ConnectionError(f"{self.host}: SSH channel closed")
            return data

        size, = struct.unpack("!I", read(4))
        if size > 32*1024*1024:
            raise ConnectionError("Invalid stream header")
        header = json.loads(zlib.decompress(read(size)))
        if "error" in header:
            raise RuntimeError(header["error"])
        self.wire_bytes = 4 + size + sum(n for k, n in header["blocks"])
        for key, n in header["blocks"]:
            data = read(n)
            if key == "png":
                return data
            raw = zlib.decompress(data)
            if digest(raw) != key:
                raise ConnectionError("Bad geometry digest")
            self.cache[key] = raw
        return header["value"]

    def info(self):
        if self.host:
            return tuple(self.request("info"))
        info = ba(self.name, "session.info")
        return info["pid"], info["command_count"]

    def mesh(self):
        if not self.host:
            return evaluate(self.name, self.code)
        patch = self.request("mesh")
        self.state.update(patch["set"])
        for key in patch["drop"]:
            self.state.pop(key, None)
        meta = {k: v for k,v in self.state.items() if ":" not in k and k != "order"}
        meta["meshes"], keys = [], []
        for name in self.state["order"]:
            obj = {k: self.state[k+":"+name] for k in ("matrix", "colors", "sizes")}
            meta["meshes"].append(dict(obj, name=name))
            keys.extend(self.state["arrays:"+name])
        self.cache = {k: self.cache[k] for k in set(keys)}
        print(f"remote mesh: {self.wire_bytes} bytes; {len(patch['set'])} changed fields", flush=True)
        return meta, b"".join(self.cache[k] for k in keys)

    def lint(self):
        if self.host:
            value = self.request("lint")
            if value is not None:
                self.report = value
            return self.report
        return ba(self.name, "lint", "--include-static")

    def cycles(self, path, options):
        if self.host:
            path.write_bytes(self.request("cycles", options=options))
        else:
            ba(self.name, "render.frame", "--json", json.dumps(dict(options, path=str(path))))


if __name__ == "__main__":
    serve_remote()
