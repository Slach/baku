# ba-hair-gpu

A headless guide-strand library and a Blender **binary** playback path. No
daemon initialization, new command registration, Blender patch, or MCP schema.
Applications own GPU admission, device lifetime and scheduling. The library
takes an existing `wgpu` 30 device and queue. The examples select only
hardware Vulkan (Linux), Metal (macOS) or DX12 (Windows).

## Reproduce a take

From the Baku workspace, with `ba` on PATH. Choose a new cache name for each
bake. The fixture and bake programs do not need Blender. Playback does.

```sh
cargo build --locked --release -p ba-hair-gpu --examples
target/release/examples/fixture coils 2000 > coils.json
ba gpu run -- target/release/examples/bake --pc2 coils.json
ba --session guide-check session.reset
ba --session guide-check script crates/ba-hair-gpu/examples/curves.js \
  --root "$PWD" --timeout_ms 120000 \
  --params '{"input":"coils.json","cache":"coils.pc2"}'
ba --session guide-check session.save --path "$PWD/guide-check.blend"
ba --session guide-check session.shutdown
```

Use `whip`, `spin`, `gust`, `coils` or `collar` with 1–8,192 independent
guides. `bake case.json ...` without `--pc2` is measurement-only. `--pc2`
stages a new file on the destination filesystem and publishes it only if
the sampled root, segment-strain and swept-contact checks pass. The JSON
report is emitted even for disqualified runs. Keep the PC2 file alongside
the master and relink its Mesh Cache path when moving the project.

`examples/curves.js` expects an empty disposable scene and displays the
**guides** in local space, no anatomy or beauty rig. It measures the
native PC2 reader and GN curve transfer; the last tip trace can be
checked against the input plus binary offsets. The actual renderer remains
Blender. A production groom can instead cache dense `CURVES` just once:

1. Grow on an actual UV surface; store stable root and neighbourhood IDs.
   Keep the near-root part of the curve attached to the evaluated skin.
2. Assign each moving point a stable guide edge index and fraction in
   normalized rest arc length. For each actor, keep guide and follicle
   order and counts fixed over time.
3. Read the PC2 file into a non-rendering vertex-only carrier with a
   `MESH_CACHE` modifier (`PC2`, scene frame mode, `frame_start=1`).
   GN Object Info in original space → two Sample Index reads → interpolate
   offsets → Set Position. Pin static/root points to zero displacement.
   The carrier never supplies skin or render geometry. Check dense tips
   against the final costume; a guide pass alone does not certify children.

## Data contract

`points` is an ordered flat array of XYZ triples in head-local **metres**.
Every 33 consecutive points form one open guide with 32 nonzero edges.
`frames` contains one pose per displayed frame, also in metres. The
example uses 24 fps. `origin`, an **xyzw** unit `rotation` and world
`wind` (m/s) are required. `spheres` contains at most eight world-space
`[x,y,z,radius]` colliders with stable identity and radius. `scale`
divides local offsets when the destination object's transform includes
uniform scale. `pre` adds unmeasured frames at the initial pose. A single
optional `roll` in radians applies to every edge in the example; the Rust
API accepts independent intrinsic material roll per edge.

```text
points: [ [x,y,z], ... ]       # 33 * guide_count
frames: [ {origin:[x,y,z], rotation:[x,y,z,w], wind:[x,y,z],
           spheres:[[x,y,z,r], ...]}, ... ]
pre: 24, scale: 1, substeps: 5
bend: 0.000026, twist: 0, margin: 0.016
drag: 3.6, friction: 0.17, cohesion: 7
```

For each frame the cache stores a contiguous **guide-major** array of
XYZ offsets (little-endian f32). Index = `guide*33 + knot`. Header: the
12-byte `POINTCACHE2\0` signature, version 1, vertex count, start 0.0,
sample spacing 1.0 and frame count. Total size = `32 + frames*guides*33*12`.
For 2,000 guides that is 792,000 bytes per frame before the header. The
directors stay on the device, so off-axis render details that need true
material spin require an additional director channel or a guide-frame
reconstruction.

## Model and boundaries

- A reduced, unshearable Cosserat-style rod: split positional prediction,
  orientation and length projection. Store the relative rest quaternion
  between consecutive material frames; preserve intrinsic bend and roll
  even for non-planar coils. One workgroup per strand, 32 lanes predicting
  free knots in parallel. Lane zero finalizes the root-to-tip dependency in
  shared memory. This is directional, not an implicit VBD/Newton solver.
- For a fixed parent and normalized inverse inertia, the one-sided XPBD
  angular projection leaves a fraction `compliance/(dt²+compliance)` of
  error. Limit the curvature correction and angular change relative to
  the carried frame. Shortest swing tracks the projected tangent, with
  separately compliant axial roll. Zero twist compliance locks additional
  roll, not the strand's absolute rotation. FTL projects each edge to rest
  length. Drag, bounded shock transport and velocity damping are deliberate
  production approximations; no claim of physical energy conservation.
- A bounded, head-centred 32³ direct spatial hash computes prior-frame mean
  velocity and centre of mass for 32 mm cells with fixed-point integer
  atomics. This approximates inter-strand friction and cohesion. It is not
  pairwise fibre CCD or topological braid preservation. The grid is skipped
  when both interactions are zero.
- Collision uses a union of closed, translating sphere SDFs. A closest
  approach check constrains relative motion, then a tangent cone or endpoint
  cap keeps a projected edge outside a sphere. A later contact can invalidate
  an earlier one. The CPU interval audit independently classifies *whole*
  linearly swept edges against translating spheres, including between-frame
  impacts with all four endpoint samples clear. It reports unresolved
  intervals instead of silently certifying them. This does not cover arbitrary
  swept triangles, subframe spline interpolation, hair-hair CCD, or a two-way
  cloth response. Inspect the actual dense animated groom separately.

`mean_ms` and `p95_ms` time the synchronous call, including uniform upload,
submission, synchronization and mapped guide readback. Validation, PC2 and
file I/O are outside that timer. Adapter pass timestamp fields, when
available, are diagnostic only. Do not compare a kernel-only time to the
total frame. The initial pose, collider fit, guide resolution and machine
occupancy are part of any benchmark.

## Checks

```sh
cargo test --locked -p ba-hair-gpu
cargo clippy --locked --all-targets -p ba-hair-gpu -- -D warnings
cargo test --locked --manifest-path tear/Cargo.toml --test pbt_hair_gpu
ba gpu run -- cargo test --release -p ba-hair-gpu --test gpu_hair -- --ignored --nocapture
```

The hardware test fails on a CPU adapter. The Tear properties exercise
rig-space invariance, interior swept contact, rest-frame conditioning and
binary-cache shape/length constraints without acquiring an adapter.

Design references: [Fast Simulation of Inextensible Hair and Fur](https://matthias-research.github.io/pages/publications/FTLHairFur.pdf),
[Position and Orientation Based Cosserat Rods](https://dl.acm.org/doi/10.5555/2982818.2982842),
[XPBD](https://doi.org/10.1145/2994258.2994272),
[Stable Cosserat Rods](https://graphics.cs.utah.edu/research/projects/stable-cosserat-rods/),
and [Blender 5.3 Hair Dynamics](https://docs.blender.org/manual/en/5.3/modeling/geometry_nodes/simulation/hair_dynamics.html).
