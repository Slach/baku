"""Workspace discovery and dedicated file opens, communicating by atomic snapshots."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import uuid

from session_link import Session, sessions, target


def publish(job, doc, done=False):
    temp = job/"writing"
    temp.write_text(json.dumps(doc, ensure_ascii=False))
    temp.replace(job/("done" if done else "progress"))


def catalog(job, request):
    rows = []
    local = sessions()
    for name in local:
        rows.append(dict(kind="session", title=name, path=name))
    roots = {Path(p).expanduser().resolve() for group in request["roots"] for p in group.split(os.pathsep) if p}
    recent = job.parent/"ui-recent.json"
    paths = json.loads(recent.read_text()) if recent.exists() else []
    for root in sorted(roots):
        if not root.is_dir():
            continue
        for directory, dirs, files in os.walk(root):
            dirs[:] = sorted(d for d in dirs if not d.startswith(".") and d not in
                             {"node_modules", "deps", "target", "history", "pkg", "vendor"})
            for name in sorted(files):
                if name == "project.json" or name.lower().endswith(".blend"):
                    paths.append(str(Path(directory)/name))
            if len(paths) >= 160:
                break
    for path in dict.fromkeys(paths):
        file = Path(path)
        if not file.is_file():
            continue
        film = file.name == "project.json"
        rows.append(dict(kind="film" if film else "blend", path=path,
                         title=file.parent.name if film else file.name))
    publish(job, dict(rows=rows))
    errors = []
    for host in dict.fromkeys(request["hosts"].split(",")):
        if not host.strip():
            continue
        link = None
        try:
            link = Session(host.strip()+":discovery")
            for name in link.request("list"):
                rows.append(dict(kind="session", title=name, path=f"{link.host}:{name}"))
        except (RuntimeError, OSError, ValueError) as exc:
            errors.append(f"{host}: {exc}")
        finally:
            if link:
                link.close()
    return dict(rows=rows, error="; ".join(errors))


def asset(job, request):
    path = request["path"]
    if not path:
        if sys.platform != "darwin":
            raise ValueError("Set --assets to a project directory")
        pick = subprocess.run(["osascript", "-e",
            'POSIX path of (choose file with prompt "Select a .blend or project.json")'],
            capture_output=True, text=True)
        if pick.returncode:
            return {}
        path = pick.stdout.rstrip("\n")
    file = Path(path).resolve(strict=True)
    if file.name == "project.json":
        answer = dict(film=str(file.parent))
    elif file.suffix.lower() == ".blend":
        # Always use a new session. An open cannot replace unsaved work.
        name = "studio-"+uuid.uuid4().hex[:10]
        exe = shutil.which("ba") or str(Path.home()/".local/bin/ba")
        proc = subprocess.run([exe, "--session", name, "session.open", "--path", str(file)],
                              capture_output=True, text=True, timeout=180)
        if proc.returncode:
            raise RuntimeError(proc.stderr or proc.stdout)
        answer = dict(session=name)
    else:
        raise ValueError("Choose a .blend or project.json")
    recent = job.parent/"ui-recent.json"
    paths = json.loads(recent.read_text()) if recent.exists() else []
    tmp = job/"recent"
    tmp.write_text(json.dumps(list(dict.fromkeys([str(file), *paths]))[:16]))
    tmp.replace(recent)
    return answer


def main(job):
    os.umask(0o077)
    try:
        request = json.loads((job/"request").read_text())
        answer = {"catalog": catalog, "asset": asset}[request["kind"]](job, request)
        publish(job,answer,True)
    except Exception as exc:
        publish(job,dict(error=str(exc)[:400]),True)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
