// Run with ba script in an empty scene. Supply the same rest packet as bake.
// Guide positions only. Production followers consume the accompanying
// director cache and sparse sliding corrections, not positional offsets.
const data = JSON.parse(fs.read(params.input))
const cache = fs.stat(params.cache)
const n = data.segments + 1
if (![17, 33, 65, 129].includes(n) || !Number.isFinite(data.fps) || data.fps < 12 || data.fps > 240) {
  throw Error('Explicit frame rate and arc resolution required')
}
const count = data.points.length
const frames = data.frames.length
const scale = data.scale ?? 1
if (!count || count % n || !frames || cache.bytes !== 32 + count * 12 * frames) {
  throw Error('Expected a matching PC2 guide cache')
}
const manifest = JSON.parse(fs.read(params.cache + '.json'))
if (manifest.schema !== 'baku.rod-cache/2' || manifest.guides * n !== count || manifest.frames !== frames ||
    manifest.segments + 1 !== n || manifest.fps !== data.fps || Math.abs(manifest.scale - scale) > .000001) throw Error('Stale PC2 descriptor')
const geometry = D.hair_curves.new('Solved guides')
geometry.add_curves(Array.from({length: count / n}, () => n))
const position = Float32Array.from(data.points.flat(), v => v / scale)
geometry.attributes.get('position').data.foreach_set('vector', position)
const radius = Float32Array.from({length: count}, (_, i) => 0.000012 + 0.000043 * (1 - (i % n) / (n - 1)))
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
scene.render.fps = Math.round(data.fps)
scene.render.fps_base = scene.render.fps / data.fps
scene.frame_set(1)
const samples = []
let ms = 0
for (let f = 1; f <= frames; f++) {
  const t = Date.now()
  scene.frame_set(f)
  const h = hair.evaluated_get(C.evaluated_depsgraph_get()).data
  ms += Date.now() - t
  if (h.points.length !== count || h.curves.length !== count / n) throw Error('Changing guide topology')
  const point = h.points[count - 1].position
  samples.push(Array.from(point))
}
scene.frame_set(1)
return {guides: count / n, frames, evalMsPerFrame: ms / frames, lastTip: samples}
