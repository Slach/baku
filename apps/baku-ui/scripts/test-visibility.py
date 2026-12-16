"""Tear P-UI-7: exercise the real extractor against disposable view layers."""
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import uuid

name = "visibility-"+uuid.uuid4().hex[:12]


def ba(*args, code=None):
    return json.loads(subprocess.check_output(["ba", "--session", name, *args],
                                              input=code, text=True, timeout=60))


fixture = """
function mesh(name) {
  bpy.ops.mesh.primitive_cube_add()
  C.object.name = name
  return C.object
}
const hero = mesh("Hero")
hero.shape_key_add({name:"Basis"})
const pose = hero.shape_key_add({name:"Seated"})
pose.data[0].co = [-5,-1,-1]
pose.value = .5
mesh("Rest").hide_render = true
mesh("Proxy").hide_viewport = true
mesh("Cage").display_type = "WIRE"
mesh("Collider").display_type = "BOUNDS"
mesh("Local hide").hide_set(true)
for (const mode of ["hidden","excluded"]) {
  const parent = D.collections.new(mode)
  C.scene.collection.children.link(parent)
  const child = D.collections.new(mode+" child")
  parent.children.link(child)
  const o = mesh(mode)
  for (const c of Array.from(o.users_collection)) c.objects.unlink(o)
  child.objects.link(o)
  child.objects.link(hero)
  if (mode === "hidden") parent.hide_render = true
  else C.view_layer.layer_collection.children.get(mode).exclude = true
}
C.view_layer.update()
"""

with tempfile.TemporaryDirectory() as tmp:
    ba("session.reset")
    try:
        ba("script", "-", code=fixture)
        ba("script", str(Path(__file__).with_name("evaluate.js").resolve()), "--root", tmp)
        meta = json.loads((Path(tmp)/"scene.json").read_text())
        assert [o["name"] for o in meta["meshes"]] == ["Hero"], meta
        assert struct.unpack_from("<f", (Path(tmp)/"part0").read_bytes())[0] == -3
        print("P-UI-7 visibility: only the evaluated hero survived all seven exclusions")
    finally:
        ba("session.shutdown")
