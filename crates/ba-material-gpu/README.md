# Packed materials

`ba material build --name Masonry --object Facade --preset brick --scale 2` builds a local
Principled shader. In Psychoscript, the same operation is `await ba.material.build(params)`.
Use `ba describe material.build --full` or `ba_describe` for the full contract; MCP callers use
`ba_exec` with `command:"material.build"`. The result gives the material name and packed image IDs.
A name identifies a material, **not a copy**: rebuilding replaces its graph for every user.
With `object`, the target is the active material slot (or a new first slot).

```js
await ba.material.build({
  name:"Pump paint", object:"Housing", preset:"metal_painted",
  resolution:2048, seed:21, scale:1.4,
  wear:0.55, grime:0.42, wetness:0.15,
  layers:[
    {mask:"height", invert:true, strength:0.6, roughness:0.23},
    {mask:"normal_z", strength:0.2, color:[0.31,0.23,0.13]}
  ]
});
```

- `color` and `tint` are linear RGB multipliers. Omit `preset` for solid colors or use
  `images:{albedo,roughness,metallic,height,normal}` with paths (in scripts, under `root`).
  Supplied images take precedence over corresponding generated maps. Only albedo is sRGB.
- `triplanar` uses world position scaled by scene units and metres per tile. It is world anchored:
  for moving objects use `projection:"uv"` to lock the texture to the surface. Box projection uses
  height bump, not tangent normals. UV projection uses a +Y OpenGL normal when available.
- `wear` and `grime` use the convex and concave halves of signed curvature, plus inverted AO
  for grime. Use non-overlapping UV islands for these geometry bakes. Without a usable object atlas these two
  controls use Cycles pointiness and noise, an approximation rather than a bake. Explicit `curvature`, `cavity` and `ao` layers require a UV bake.
  AO is visibility, so use `invert:true` for dirt. `height` is normalized object Z, independent
  of texture relief; `normal_z` selects upward-facing surfaces in world space.
- `ba lint --materials` opts into material diagnostics. For a comparison, pass `variants`
  to `render.contact_sheet` instead of frame or view selectors. For example:
  `[{label:"Original",material:"Pump paint",overrides:{}},{label:"Wet",material:"Pump paint",overrides:{wetness:0.75}}]`.
  Each tile starts from the original values. Variant `preset` selects a finish (e.g. `satin`),
  not a replacement set of textures.


## Texturing a scene

Use the existing names from `session.open` or `scene.inspect`. `flat_materials`
is a bounded suggestion (up to 32 local, used, simple surfaces among the first
96 materials), not a list of everything that needs work. Inspect glass,
emissive and intentionally plain surfaces before replacing them.

```js
return await ba.material.build({lint:true, materials:[
  {name:"Wall", preset:"brick", scale:1.8, grime:.55},
  {name:"Cabinet", preset:"wood", scale:1.2, coat:.22},
  {name:"Stiles", preset:"wood", scale:1.2, rotation:90, coat:.22},
  {name:"Latch", preset:"metal_brushed", tint:[1,.64,.26]},
  {name:"Porcelain", preset:"ceramic", jointless:true, pigment:[.4,.51,.55]},
  {name:"Rubber", color:[.013,.012,.011], roughness:.62}
]})
```

- Supply 1–32 unique names. Properties belong on each entry. Assign a mesh
  slot at most once; objects sharing the same mesh can share its slots.
  Inputs and target slots are checked, then graphs are staged alongside the
  originals before old nodes are removed. Use the default atomic script mode
  to undo a whole round on an exception. Results are in request order under
  `materials`. `lint:true` adds `lint` with the top five findings from
  `scene.lint` (materials enabled); diagnostics are advisory. A scan failure
  is returned as `lint.error` after the completed edits.
- Default resolution is 2048. Use 1024 for fast trials. Each unique combination
  of preset, seed, resolution, rotation and joint mode is generated once per
  call. `rotation` turns generated maps in 90° steps before deriving normals;
  `jointless:true` omits mortar or grout for modeled bricks or pottery.
  `pigment` recolors by luminance; `tint` multiplies afterwards. `coat`
  sets the minimum clearcoat before dust and layer adjustments.
- The source tiles are periodic by design. Triplanar presets vary tone across
  repeats. Irregular surfaces also use a shared coordinate warp. Prominent
  features such as grain, stone veins and worn paint blend two registrations
  of the same maps without packing extra images. Brick offsets follow whole
  courses. Supplying custom maps disables drift and alternate registration.
  Distinct seed/scale choices still matter on large continuous surfaces.
## Reproducing the GPU measurements

`cargo run --release -p ba-material-gpu --example bench -- wet_asphalt 9 42` warms the device,
then prints median hardware pass time, PNG encode time, full wall time and decoded-texel hashes
for 2048 and 4096. Wall time includes transfer and all five PNGs; it excludes Blender. Use
`WGPU_BACKEND=metal`, `vulkan` or `dx12`; on Windows, select `WGPU_DX12_COMPILER=fxc` or `dxc`.
A missing timestamp feature reports `n/a`, not a host-clock estimate.

The shader uses periodic integer coordinates, one halo around each workgroup and centred height
differences. The first and last texels coincide. Five packed planes use 9 bytes/texel, plus one
readback copy (288 MiB at 4096², excluding device overhead, PNG buffers and Blender). Generation
is bounded to two concurrent recipes per process (up to 576 MiB for output
and staging at 4K). RGB planes use uncompressed PNG blocks to reduce encoding
latency; allow roughly 30–35 MiB per distinct set of 2K maps before Blender's
decoded image buffers. The workgroup writes groups of four pixels, padding only odd pitches.

```sh
cargo test --release -p ba-material-gpu -- --include-ignored
BA_TEAR_GPU=1 cargo test --manifest-path tear/Cargo.toml --test pbt_material \
  --test pbt_material_lint --test pbt_contact_sheet_variants -- --test-threads=1
tear/run.sh --test material --runs 100
```
