// End-to-end visibility oracle for the evaluated snapshot consumed by the viewer.
import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { randomUUID } from "node:crypto"

const name = "visibility-" + randomUUID().slice(0, 12)
const run = (args, input) => execFileSync("ba", args, { input, timeout: 60000 })
const session = ["--session", name]
run([...session, "session.reset"])
try {
  run([...session, "script", "-"], `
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
  if (mode === "hidden") parent.hide_viewport = true
  else C.view_layer.layer_collection.children.get(mode).exclude = true
}
C.view_layer.update()
`)
  const bytes = run(["session", "watch", name, "--once", "--format", "binary"])
  const end = 4 + bytes.readUInt32BE()
  const snapshot = JSON.parse(bytes.subarray(4, end))
  assert.equal(snapshot.schema, "baku.scene-delta/1")
  assert.deepEqual(snapshot.objects.map(o => o.name), ["Hero"])
  assert.equal(snapshot.meshes.length, 1)
  assert.equal(bytes.length - end, snapshot.meshes[0].bytes)
  assert.equal(bytes.readFloatLE(end + 8), -3)
  console.log("P-UI-7 visibility: evaluated hero survived all seven exclusions")
} finally {
  run([...session, "session.shutdown"])
}
