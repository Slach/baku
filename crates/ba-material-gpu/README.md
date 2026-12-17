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
  for grime. Use non-overlapping UV islands for these geometry bakes. With no UVs these two
  controls use noise instead. Explicit `curvature`, `cavity` and `ao` layers require a UV bake.
  AO is visibility, so use `invert:true` for dirt. `height` is normalized object Z, independent
  of texture relief; `normal_z` selects upward-facing surfaces in world space.
- `ba lint --materials` opts into material diagnostics. For a comparison, pass `variants`
  to `render.contact_sheet` instead of frame or view selectors. For example:
  `[{label:"Original",material:"Pump paint",overrides:{}},{label:"Wet",material:"Pump paint",overrides:{wetness:0.75}}]`.
  Each tile starts from the original values. Variant `preset` selects a finish (e.g. `satin`),
  not a replacement set of textures.

## Reproducing the GPU measurements

`cargo run --release -p ba-material-gpu --example bench -- wet_asphalt 9 42` warms the device,
then prints median hardware pass time, PNG encode time, full wall time and decoded-texel hashes
for 2048 and 4096. Wall time includes transfer and all five PNGs; it excludes Blender. Use
`WGPU_BACKEND=metal`, `vulkan` or `dx12`; on Windows, select `WGPU_DX12_COMPILER=fxc` or `dxc`.
A missing timestamp feature reports `n/a`, not a host-clock estimate.

The shader uses periodic integer coordinates, one halo around each workgroup and centred height
differences. The first and last texels coincide. Five packed planes use 9 bytes/texel, plus one
readback copy (288 MiB at 4096², excluding device overhead, PNG buffers and Blender). Generation
is serialized per process. The workgroup writes groups of four pixels, padding only odd pitches.

```sh
cargo test --release -p ba-material-gpu -- --include-ignored
BA_TEAR_GPU=1 cargo test --manifest-path tear/Cargo.toml --test pbt_material \
  --test pbt_material_lint --test pbt_contact_sheet_variants -- --test-threads=1
tear/run.sh --test material --runs 100
```
