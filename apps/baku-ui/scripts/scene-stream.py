"""One private mailbox per viewer. Only the worker waits for the Blender daemon."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import numpy as np

# Right-handed Blender Z up -> renderer Y up
BASIS = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]])
EVALUATE = Path(__file__).with_name("evaluate.js").resolve()


def bounds(points):
    p = points.reshape(-1, 3)
    return np.concatenate((p.min(0), p.max(0))).tolist()


def candidates(a, b):
    """Split pairs by median centre, pruning disjoint triangle bounds first."""
    for _ in range(2):
        lo, hi = b.min((0, 1)), b.max((0, 1))
        a = a[((a.max(1) >= lo) & (a.min(1) <= hi)).all(1)]
        if not len(a):
            return
        a, b = b, a
    if len(a) * len(b) <= 16384:
        hits = ((a.max(1)[:, None] >= b.min(1)) & (a.min(1)[:, None] <= b.max(1))).all(2)
        i, j = hits.nonzero()
        if len(i):
            yield a[i], b[j]
        return
    if len(b) > len(a):
        a, b = b, a
    mid = len(a) // 2
    center = a.mean(1)
    order = center[:, np.ptp(center, axis=0).argmax()].argpartition(mid)
    yield from candidates(a[order[:mid]], b)
    yield from candidates(a[order[mid:]], b)


def crossings(a, b):
    """Clip the edges of each triangle against the other, in both directions."""
    dot = lambda x, y: (x*y).sum(-1)
    for left, right in candidates(a, b):
        points = []
        for x, y in [(left, right), (right, left)]:
            ab = (y[:, 1] - y[:, 0])[:, None]
            ac = (y[:, 2] - y[:, 0])[:, None]
            direction = np.roll(x, -1, axis=1) - x
            h, offset = np.cross(direction, ac), x - y[:, :1]
            q = np.cross(offset, ab)
            with np.errstate(divide="ignore", invalid="ignore"):
                det = dot(ab, h)
                u, v, t = dot(offset, h)/det, dot(direction, q)/det, dot(ac, q)/det
                valid = (u >= 0) & (v >= 0) & (u+v <= 1) & (t >= 0) & (t <= 1)
                points.append(np.where(valid[..., None], x + direction*t[..., None], np.nan))
        p = np.concatenate(points, axis=1)
        p = p[np.isfinite(p[:, :, 0]).sum(1) >= 2]
        if len(p):
            row = np.arange(len(p))
            axis = (np.nanmax(p, 1) - np.nanmin(p, 1)).argmax(1)
            values = p[row, :, axis]
            yield np.stack((p[row, np.nanargmin(values, 1)], p[row, np.nanargmax(values, 1)]), 1)


def convert(root, output):
    meta = json.loads((root/"scene.json").read_text())
    pose = []
    if "frustum" in meta:
        matrix = BASIS @ np.asarray(meta["transform"])[:3]
        eye = matrix[:, 3]
        pose = [*eye, *(eye-matrix[:, 2]), *matrix[:, 1], *meta["frustum"]]
    packet = {k: meta[k] for k in ("aspect", "camera", "lens", "blend", "frame")}
    parts, geometry = [], {}
    raw = b"".join((root/f"part{i}").read_bytes() for i in range(meta["chunks"]))
    offset = 0
    with output.open("wb") as fd:
        for obj in meta["meshes"]:
            arrays = []
            for i, size in enumerate(obj["sizes"]):
                arrays.append(np.frombuffer(raw, "<f4" if i in (0, 6) else "<i4", size, offset))
                offset += 4*size
            positions, sizes, mats, vertices, loops, polygons, normals = arrays
            matrix = BASIS @ np.asarray(obj["matrix"])[:3]
            xyz = positions.reshape(-1, 3) @ matrix[:, :3].T + matrix[:, 3]
            normal = normals.reshape(-1, 3) @ np.linalg.pinv(matrix[:, :3])
            normal /= np.maximum(1e-12, np.linalg.norm(normal, axis=1, keepdims=True))
            loops = loops.reshape(-1, 3)
            vertices = vertices.reshape(-1, 3)
            if np.linalg.det(matrix[:, :3]) < 0:
                vertices, loops = vertices[:, ::-1], loops[:, ::-1]
            # Opposite edge is real iff its two loops are adjacent in the polygon.
            d = abs(np.roll(loops, 1, axis=1) - np.roll(loops, -1, axis=1))
            mask = ((d == 1) | (d == sizes[polygons, None]-1)) @ [1, 2, 4]
            stream = np.zeros((*vertices.shape, 8), dtype="<f4")
            stream[:, :, :3], stream[:, :, 3:6] = xyz[vertices], normal[loops]
            stream[:, 0, 6] = 1
            stream[:, :, 7] = mask[:, None]*2
            stream[:, 1, 7] += 1
            geometry[obj["name"]] = xyz[vertices]
            for slot in np.unique(mats[polygons]):
                group = stream[mats[polygons] == slot]
                color = obj["colors"][slot] if 0 <= slot < len(obj["colors"]) else [.55]*3
                parts.append(dict(name=obj["name"], bounds=bounds(group[:, :, :3]),
                                  color=color, count=len(group)*3))
                group.tofile(fd)
    boxes = [p["bounds"] for p in parts]
    return dict(**packet, pose=pose, parts=parts, objects=list(geometry), zones=[],
                bounds=bounds(np.asarray(boxes)) if boxes else []), geometry


def evidence(geometry, report):
    zones = []
    for hit in report.get("findings", []):
        names = hit.get("objects", [])
        if len(names) == 2 and all(k in geometry for k in names) and hit.get("intersecting_tris"):
            for segments in crossings(*(geometry[k] for k in names)):
                zones.extend(segments.ravel().tolist())
        elif len(names) == 1 and names[0] in geometry and "triangle" in hit:
            tris = geometry[names[0]]
            if 0 <= hit["triangle"] < len(tris):
                tri = tris[hit["triangle"]]
                zones.extend(np.stack([tri, np.roll(tri, 1, axis=0)], 1).ravel().tolist())
    return zones


def serve(session, mailbox, parent):
    def ba(*args):
        proc = subprocess.run(["ba", "--no-start", "--session", session, *args],
                              capture_output=True, text=True, timeout=120)
        if proc.returncode:
            raise RuntimeError(proc.stderr or proc.stdout)
        return json.loads(proc.stdout)

    def publish(name, value):
        tmp = mailbox/(name+".tmp")
        tmp.write_text(json.dumps(value, allow_nan=False))
        tmp.replace(mailbox/name)

    expected, digest, aspect = None, None, 1.5
    while mailbox.is_dir() and not (mailbox/"stop").exists():
        try:
            os.kill(parent, 0)
        except ProcessLookupError:
            break
        try:
            if (mailbox/"cycles").exists():
                token = (mailbox/"cycles").read_text()
                (mailbox/"cycles").unlink()
                path = mailbox/f"{int(token)}.png"
                ba("render.frame", "--json", json.dumps(dict(
                    engine="CYCLES", width=960, height=min(1440, max(4, round(960/aspect))),
                    percentage=100, samples=4, path=str(path), file_format="PNG", attach="none")))
                publish("preview", dict(token=token, path=str(path)))
            if not (mailbox/"ready").exists():
                info = ba("session.info")
                serial = info["pid"], info["command_count"]
                force = (mailbox/"refresh").exists()
                if serial != expected or force:
                    (mailbox/"refresh").unlink(missing_ok=True)
                    with tempfile.TemporaryDirectory(dir=mailbox) as tmp:
                        ba("script", str(EVALUATE), "--root", tmp)
                        output = mailbox/"vertices"
                        packet, geometry = convert(Path(tmp), output)
                        aspect = packet["aspect"]
                        fingerprint = hashlib.sha256(output.read_bytes())
                        fingerprint.update(json.dumps(packet).encode())
                        key = fingerprint.hexdigest()
                        if force or digest != key:
                            # Never hold an interactive update hostage to a BVH lint sweep.
                            publish("ready", dict(packet=packet, key=key))
                            digest = key
                    report = ba("lint", "--include-static")
                    report["findings"].sort(key=lambda h: h.get("kind") != "clipping")
                    after = ba("session.info")
                    # A command concurrent with evaluation invalidates the evidence.
                    # Re-evaluate immediately rather than acknowledging the other editor.
                    if (after["pid"], after["command_count"]) != (serial[0], serial[1]+3):
                        expected = None
                        continue
                    publish("evidence", dict(key=key, lint=report, zones=evidence(geometry, report)))
                    expected = serial[0], serial[1]+4
                    del geometry
                    continue
                else:
                    expected = serial[0], serial[1]+1
        except (OSError, RuntimeError, ValueError, IndexError, KeyError, subprocess.TimeoutExpired) as error:
            print(error, file=sys.stderr, flush=True)
            if mailbox.exists():
                publish("error", str(error)[:512])
            expected = None
            time.sleep(1)
        # Manual refresh and Cycles requests wake sooner than idle revision checks.
        deadline = time.monotonic()+.25
        while time.monotonic() < deadline:
            if any((mailbox/name).exists() for name in ("cycles", "refresh", "stop")):
                break
            time.sleep(min(.05, max(0, deadline-time.monotonic())))
    for name in ("vertices", "ready", "evidence", "preview", "stop", "error", "cycles", "refresh"):
        (mailbox/name).unlink(missing_ok=True)
    log = mailbox/"log"
    if log.is_file() and not log.stat().st_size:
        log.unlink()
        try:
            mailbox.rmdir()
        except OSError:
            pass


if __name__ == "__main__":
    os.umask(0o077)
    serve(sys.argv[1], Path(sys.argv[2]).resolve(), int(sys.argv[3]))
