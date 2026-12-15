# GPU liquid: a gated release

Use one set of **world-space** dimensions and source-frame keys for the visible set and the solver. Add the surrounding wall, lintel, sill and props to the solve. A rendered mesh alone has no collision effect.

This small `ba script` example fills the upstream side of a pair of sliding doors. The lower face of each door meets the closed bottom of the domain. It checks that the room at negative Y stays dry through frame 12.

```js
const colliders = []
function box(id, center, half_extents, keyframes = []) {
  colliders.push({id, shape: {Box: {center, half_extents}}, sticky: true, keyframes})
}
for (const s of [-1, 1]) {
  box('leaf' + s, [s*.20, 0, .40], [.20, .020, .40], [
    {frame: 12, translation: [0, 0, 0]},
    {frame: 35, translation: [s*.42, 0, 0]}
  ])
  box('jamb' + s, [s*.50, 0, .40], [.10, .075, .40])
}
box('lintel', [0, 0, 1], [.60, .075, .20])
return ba.fluid.solve({
  preset: 'arterial_blood', frames: 40, fps: 60,
  domain_min: [-.6, -1, 0], domain_max: [.6, 1, 1.2], resolution: [48, 80, 48],
  max_particles: 100000, colliders,
  emitters: [{
    shape: {Box: {min: [-.45, .086, .04], max: [.45, .80, .76]}},
    initial_velocity: [0, -1.5, 0], particles_per_cell: 3, continuous: false
  }],
  dry_witness: {min: [-.6, -1, 0], max: [.6, 0, 1.2], through: 12},
  receivers: 'auto', // optional: this is the default
  meshing: {surface_scale: 2},
  whitewater: {velocity_threshold: 1.2, crest_threshold: .08, lifetime_s: .8},
  sequence_dir: 'gate', output_object: 'Release'
}).gpu_fluid
```

- Distances are metres. Emitters use box `min`/`max`; collider boxes use **half** extents. Emitter cylinders are along +Y with full `height`; collider cylinders are along Z with `half_height`.
- Keyframes prescribe rigid **liquid** obstacles: plane, box, sphere, capsule or cylinder. Translation is an absolute offset from the bind pose. Optional `rotation: [x,y,z,w]` is a unit quaternion. Give every member of a rigid assembly the same `pivot` and keys. The default pivot is the shape centre. Use distinct increasing integer frames. Poses hold outside the keys; intervening translations are linear and rotations take the shortest arc. Sample eased Blender motion densely. Do not combine keys with the stationary conveyor boundary's velocity overrides. Triangle meshes use a static voxel band.
- Keys apply at the end of each source frame. `fps` advances the simulation; `preroll` adds warm-up steps, and `stride` holds output samples without skipping physics. `start_frame: 0` seeds a reservoir at the start of warm-up. Match playback keys to the same clock; use `stride: 1` through a release.
- Keep the largest domain extent/resolution ratio at or below 25 mm. `allow_coarse: true` (`--allow-coarse`) is a diagnostic preview override. `meshing.surface_scale: 2` (`--surface-scale 2`) allocates sparse 8³ pages at half pitch. This refines the surface, not the pressure grid. A truncated surface fails publication. Size the initial fill at `volume × particles_per_cell / dx³` plus headroom.
## Wet walls and moving props

Set `sticky: true` on **each collider** that should catch blood or water trails. Include the inner side walls, rear wall and doorway returns. With `receivers: "auto"` (the default), each enabled sticky box gets all six faces, including the backs of sliding doors. Planes cover the solve domain and mesh triangles use outward winding. Spheres, capsules and cylinders have local curved charts. Wetting follows the same rigid keys as the surface; triangle meshes use the existing static collision band.

Automatic charts target a common 6.5 mm pitch and coarsen together if needed to fit the memory budget and four-million-texel atlas. `layers.wetting` reports chart and texel counts. An explicit array replaces automatic selection: for example `receivers: [{collider:"leaf-1", face:"+y", resolution:[96,160]}]` selects one box face, even if the collider is non-sticky. Box faces accept `+x`, `-x`, `+y`, `-y`, `+z`, `-z`. Use `receivers: []` to disable the layer. CLI preset solves use `--receivers auto` by default or `--receivers none` to opt out. If you pass a `layers` list, include `wetting` to publish it.

`wetting` records local optical contact and runoff. `thin_film` is a separate planar fluid solver with fractional mass transfer. They share subcell contour reconstruction and a feathered wet mask. Cache playback derives those contours from the stored fields, including V3 grids; it cannot add contact to a face that was never recorded.

## Playback and checks

`sequence.json` indexes the liquid mesh (`frame_####.bfluid`), every live secondary (`spray_####.bfluid`) and enabled compressed grids (`*.ba_mseq`). The point track carries radius, velocity, kind, slot, lifetime and age. A slot persists while the drop lives and can be reused after retirement. The reader also exposes legacy embedded secondaries.

`ba.fluid.import_sequence({sequence_dir:'gate', output_object:'Replay'})` creates ordinary keyed Blender objects, shared droplet instances and Cycles materials. `materials:{liquid:'MyGlass',spray:'MyDrops'}` selects existing materials per layer. Set `auto_material:false` for an unshaded inspection. For a single sample, use `ba.fluid.load_sequence_frame({sequence_dir:'gate',object:'Points',layer:'spray',frame:30})`.

Check `dry_witness` (substep centres and sampled mesh vertices), `mesh.max_abs_change_percent` (signed enclosed volume relative to the first nonempty mesh), and `liquid` (speed, primary speed limits, CFL-limited frames, oldest spray, samples, rejected birth requests). Inflow, drains and transfer to mobile film change the physical bulk volume. Inspect every opening frame with `scene.overlaps` using the **visible** fluid object, the evaluated door/wall/prop meshes, `include_children:true`, `exact:true` and `frame`. Inspect impact and retreat too. Moving an extracted mesh or adding a smoothing modifier invalidates its measured clearance.

Run the full-scale acceptance fixtures in release on a real GPU:

```sh
cargo test --locked --release -p ba-fluid-gpu --test v3 -- --include-ignored --test-threads=1 --nocapture
cargo test --locked --manifest-path tear/Cargo.toml --test mbt_fluid_gpu --test pbt_fluid_gpu
cargo test --locked -p ba-daemon --test fluid_sequence -- --ignored --test-threads=1
```
