// Run with ba script in an empty scene. Supply the same rest packet as bake.
// This displays the solved guide layer in head space. Production children use
// two indexed reads and their stored interpolation weight instead of Index.
const data = JSON.parse(fs.read(params.input))
const cache = fs.stat(params.cache)
const count = data.points.length
const frames = data.frames.length
const scale = data.scale ?? 1
if (!count || count % 33 || !frames || cache.bytes !== 32 + count * 12 * frames) {
  throw Error('Expected a matching 32-segment PC2 guide cache')
}
const geometry = D.hair_curves.new('Solved guides')
geometry.add_curves(Array.from({length: count / 33}, () => 33))
const position = Float32Array.from(data.points.flat(), v => v / scale)
geometry.attributes.get('position').data.foreach_set('vector', position)
const radius = Float32Array.from({length: count}, (_, i) => 0.000012 + 0.000043 * (1 - (i % 33) / 32))
geometry.attributes.new('radius', 'FLOAT', 'POINT').data.foreach_set('value', radius)
const material = D.materials.new('Guide fibres')
material.use_nodes = true
const g = material.node_tree
const bsdf = g.nodes.new('ShaderNodeBsdfHairPrincipled')
bsdf.model = 'CHIANG'
bsdf.parametrization = 'MELANIN'
g.links.new(bsdf.outputs[0], g.nodes.get('Material Output').inputs.get('Surface'))
geometry.materials.append(material)
const hair = D.objects.new('Solved guides', geometry)
C.scene.collection.objects.link(hair)
const mesh = D.meshes.new('Native offsets')
mesh.from_pydata(Array.from({length: count}, () => [0, 0, 0]), [], [])
mesh.update()
const carrier = D.objects.new('Guide cache', mesh)
C.scene.collection.objects.link(carrier)
carrier.hide_render = true
carrier.display_type = 'WIRE'
const reader = carrier.modifiers.new('PC2', 'MESH_CACHE')
reader.cache_format = 'PC2'
reader.filepath = cache.path
reader.frame_start = 1
const tree = D.node_groups.new('Read guide cache', 'GeometryNodeTree')
for (let side of ['INPUT', 'OUTPUT']) {
  tree.interface.new_socket({name: 'Geometry', in_out: side, socket_type: 'NodeSocketGeometry'})
}
const node = (name,x,y) => {
  const n = tree.nodes.new(name)
  n.location = [x,y]
  return n
}
const input = node('NodeGroupInput', -600, 200)
const object = node('GeometryNodeObjectInfo', -600, 0)
object.transform_space = 'ORIGINAL'
object.inputs.get('Object').default_value = carrier
const sample = node('GeometryNodeSampleIndex', -270, 0)
sample.data_type = 'FLOAT_VECTOR'
sample.domain = 'POINT'
tree.links.new(object.outputs.get('Geometry'), sample.inputs.get('Geometry'))
tree.links.new(node('GeometryNodeInputPosition',-600,-320).outputs[0], sample.inputs.get('Value'))
tree.links.new(node('GeometryNodeInputIndex',-600,-420).outputs[0], sample.inputs.get('Index'))
const move = node('GeometryNodeSetPosition', 20, 180)
tree.links.new(input.outputs[0], move.inputs[0])
tree.links.new(sample.outputs[0], move.inputs.get('Offset'))
tree.links.new(move.outputs[0], node('NodeGroupOutput',240,200).inputs[0])
hair.modifiers.new('Guide positions', 'NODES').node_group = tree
const scene = C.scene
scene.frame_start = 1
scene.frame_end = frames
scene.render.fps = data.fps ?? 24
scene.render.fps_base = 1
scene.frame_set(1)
const samples = []
let ms = 0
for (let f = 1; f <= frames; f++) {
  const t = Date.now()
  scene.frame_set(f)
  const h = hair.evaluated_get(C.evaluated_depsgraph_get()).data
  ms += Date.now() - t
  if (h.points.length !== count || h.curves.length !== count / 33) throw Error('Changing guide topology')
  const point = h.points[count - 1].position
  samples.push(Array.from(point))
}
scene.frame_set(1)
return {guides: count / 33, frames, evalMsPerFrame: ms / frames, lastTip: samples}
