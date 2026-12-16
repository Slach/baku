// Runs inside the named daemon. Keep large typed arrays off the JSON channel.
C.view_layer.update()
const scene = C.scene, graph = C.evaluated_depsgraph_get()
const matrix = o => Array.from(o.matrix_world, row => Array.from(row))
const render = scene.render
const aspect = render.resolution_x * render.pixel_aspect_x / (render.resolution_y * render.pixel_aspect_y)
const camera = scene.camera?.evaluated_get(graph)
const data = camera?.data
const meta = {
  aspect, frame: scene.frame_current, blend: D.filepath, meshes: [],
  camera: camera?.name || "", lens: data?.lens || 0,
  transform: camera ? matrix(camera) : null,
}
if (data?.type === 'PERSP') {
  const vertical = data.sensor_fit === 'VERTICAL' || (data.sensor_fit === 'AUTO' && aspect < 1)
  const sensor = data.sensor_fit === 'VERTICAL' ? data.sensor_height : data.sensor_width
  meta.frustum = [2 * Math.atan(sensor / (2 * data.lens * (vertical ? 1 : aspect))), data.clip_start, data.clip_end]
}
function copy(collection, key, width, Type = Int32Array) {
  const a = new Type(collection.length * width)
  collection.foreach_get(key, a)
  return a
}
function color(slot) {
  const mat = slot.material
  const shader = mat?.node_tree?.nodes.get('Principled BSDF')
  return Array.from(shader?.inputs.get('Base Color')?.default_value || mat?.diffuse_color || [.55,.55,.55]).slice(0,3)
}
// Coalesce small meshes into bounded transfers; one file per attribute
// makes the daemon perform hundreds of synchronous writes on product scenes.
let chunk = 0, used = 0
const buffer = new Uint8Array(512*1024)
function append(array) {
  const bytes = new Uint8Array(array.buffer, array.byteOffset, array.byteLength)
  for (let at=0; at<bytes.length;) {
    const n = Math.min(buffer.length-used, bytes.length-at)
    buffer.set(bytes.subarray(at,at+n),used)
    at += n
    used += n
    if (used === buffer.length) {
      fs.write_bytes('part'+chunk++,buffer)
      used = 0
    }
  }
}
// Intersect the active view layer with renderable collection paths. A mesh
// linked into multiple collections survives if at least one path is visible.
const visible = new Set()
function visit(layer) {
  const collection = layer.collection
  if (layer.exclude || layer.hide_viewport || collection.hide_viewport || collection.hide_render) return
  for (const object of collection.objects) visible.add(object.name)
  for (const child of layer.children) visit(child)
}
visit(C.view_layer.layer_collection)
for (const source of C.view_layer.objects) {
  if (source.type !== 'MESH' || !visible.has(source.name) ||
      source.hide_viewport || source.hide_render || !source.visible_get() ||
      source.display_type === 'WIRE' || source.display_type === 'BOUNDS') continue
  const o = source.evaluated_get(graph), mesh = o.data
  const raw = await ba.bulk.mesh_read({object:source.name, evaluated:true})
  const t = mesh.loop_triangles
  if (!t.length) continue
  const arrays = [raw.positions, raw.face_sizes, raw.material_indices, copy(t,'vertices',3),
    copy(t,'loops',3), copy(t,'polygon_index',1), copy(mesh.corner_normals,'vector',3,Float32Array)]
  const sizes = []
  for (const a of arrays) {
    sizes.push(a.length)
    append(a)
  }
  meta.meshes.push({name:source.name, matrix:matrix(o), colors:Array.from(o.material_slots,color), sizes})
}
if (used) fs.write_bytes('part'+chunk++,buffer.subarray(0,used))
meta.chunks = chunk
fs.write('scene.json',JSON.stringify(meta))
return chunk
