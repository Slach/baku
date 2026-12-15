# ba-hair-gpu

A headless wgpu library for simulating sparse hair guides and baking
material-frame playback for Blender. The caller owns GPU admission, device and
queue. No adapter is acquired by the geometry/validation APIs. No daemon
startup dependency, MCP command, CLI registration or Blender patch.

## Smoke test

```sh
cargo build --release --locked -p ba-hair-gpu --examples
target/release/examples/fixture tie 288 > tie.json
ba gpu run -- target/release/examples/bake --pc2 tie.json
ba --session rod-demo session.reset
ba --session rod-demo script crates/ba-hair-gpu/examples/curves.js \
  --root "$PWD" --timeout_ms 120000 --params '{"input":"tie.json","cache":"tie.pc2"}'
ba --session rod-demo session.shutdown
```

Other procedural fixtures: `hang`, `whip`, `spin`, `gust`, `coils`, `collar`.
The fast rotation probes use more substeps to resolve the 2 mm throat.
`curves.js` demonstrates the **guides** in head space, not the children,
costume or stage. The examples select hardware Vulkan on Linux, Metal on
macOS or DX12 on Windows and reject a CPU adapter.

## Model and units

- Inputs are SI: head-local metres, world pose (`origin`, quaternion **xyzw**),
  air velocity in m/s, clock in frames/s, angles in radians except the
  explicitly degree-valued `tie.angle`. `Guide` is the 32-interval convenience
  API. `Rod` groups have 16, 32, 64 or 128 intervals, with arbitrary nonzero
  lengths in [0.1, 250] mm. Split larger batches to respect adapter limits.
  Each interval has its own mass, arc length and director. The material
  length of a control chord is independent of its rendered radius.
- At 70 µm, 3 GPa, 1300 kg/m³ and ν=.35 a circular fibre has
  `µ=ρπd²/4=5.003e-6 kg/m`, `B=Eπd⁴/64=3.53576e-9 N m²`,
  `GJ=B/(1+ν)=2.619e-9 N m²`. A knot gets half the mass of each incident
  edge. The prescribed root receives the reaction. A group of slipping
  parallel fibres scales inertia and rigidity together, so the equivalent
  population enters the grid and projected area, not the radius of a solid rod.
- Reduced unshearable rod, split implicit bending and XPBD length/contact.
  The discrete bend variable is the change of the adjacent chord tangents,
  `C=e_i/l_i-e_(i-1)/l_(i-1)-κ_i`. Its norm is `2 sin(θ/2)` for a turn θ
  from straight. It approaches the full angular measure at small angles.
  Compliance `L/B` uses the mean adjacent rest length L. This is the
  **chordal** energy, not a full nonlinear SO(3) log-strain Newton solve.
  Intrinsic curvature is transported in a material basis. The free shaft has
  no head-space attraction, acceleration blend or hard curvature cap.
- For this linearized bend operator J the coupled XPBD block
  `(J M^-1 Jᵀ + diag(L/B)/h²) λ = -C` has an equivalent primal solve with
  `H=M+h² Jᵀ diag(B/L) J`. Eliminate the anchor, factor in f64 at setup and
  store `H^-1 M` and `h² H^-1 Jᵀ K` transposed. Both sides of every joint
  participate. At runtime one workgroup handles one rod. The nonlinear
  distance constraints use a tridiagonal mass-weighted Schur solve by
  parallel cyclic reduction. Compliance is zero for hard length; the optional
  elastic mode uses `l/EA`. Accumulate λ across the configured iterations.
  Report maximum distance/compliance residual and strain over **all** executed
  substeps. The split integrator is dissipative. The distance residual is
  not a proof of convergence of an exact monolithic contact/rod system.
- A swivel fixes position only. A clamp includes the half-element boundary
  compliance. A band samples a compressed aperture in the band frame,
  pins the last cross section and adds a compliant swing spring in series
  with the first half element. `K=.55 sqrt(B µ g L_free)` is a design
  parameter, not a measured elastic. The target points 65° away from local
  down. Gravity and downstream loads select the actual tangent. No prescribed
  straight length beyond the ring. The gathered path and aperture in the
  character package represent a fixed grip, not individual knot slip.
- Spin is quasi-static for a circular section. Per-edge intrinsic angles
  are **increments**. Accumulate them plus `M_end l/GJ` without wrapping.
  Reconstruct sign-safe Bishop frames along the actual deformed tangents;
  use the existing material normal at a reversal. Twist inertia, measured
  anisotropy and frictionally locked braids are outside this model.
- Aerodynamics samples velocity at segment midpoints. With `u=air−v_mid`,
  split normal and parallel components. Each component force is
  `ρ_air C d l χ |u|u/2`; use `C=1.2/.06`, share the impulse between the
  incident lumps and solve each quadratic resistance implicitly. External
  exposure is multiplied by `(1−exp(−τ))/τ` from the occupied projected area.
  Zero wind means still air. Viscous attenuation uses `exp(−rate h)`.
- Tetrahedral mass, momentum and projected-area transfers on a translating
  32³ lattice, rebuilt every substep. The box expands with the longest
  material span. Fixed-point sums are budgeted using total represented
  length; out-of-domain or excessive-speed scatter invalidates the sample.
  Suppress lone-guide cells. Mixed cells provide rate-controlled viscosity
  and optional compression pressure. This is an approximate bulk model,
  not topological preservation or pairwise hair–hair CCD.

## Contact and export

`Plane` and translating constant-radius spheres are useful manufactured
fixtures. Keep collider ordering stable. The projection applies static/kinetic
friction in the surface frame. The shader checks substep chord sweeps; the
host separately bounds entire linearly swept edges, including impacts between
clear knots. Unresolved intervals disqualify a bake. Supply intermediate poses
for large rotations: two quaternions alone cannot specify extra turns. Use
`arc_subdivisions` to bound the sagitta of a prescribed angular path.

For a dressed actor use the `baku.characters` 0.7.5 ESM helpers. Work with
the back along +Y. Create the `wardrobe` folder under the script root and
attach the action on an uncached character first.

```js
import { exportHairSurface, guideRequest } from 'esm/groom_motion.js'
exportHairSurface(D.objects.Cast, 'wardrobe')
fs.write('take.json', JSON.stringify(guideRequest(D.objects.Cast, {
  hairSurface: 'wardrobe', wind: 2, windDirection: [1, 0, 0]
})))
```

```sh
ba gpu run -- target/release/examples/bake --pc2 take.json
HAIR_SLIDE_MM=0.68 target/release/examples/follow take.json audit.json 1
```

The packet specifies `fps`, `segments`, ordered `points`, one record per
displayed `frames` pose (`origin`, `rotation`, `wind`, `spheres`), `scale`,
`pre`, physical parameters and optional `surface` and `tie`. First-pose
initialization can use a gravity-loaded placement followed by a still-air
settle. The last twelve warm samples must be below 1 mm/s maximum tip speed
when `settle` is requested. Use a new instance on a cut or GPU failure.

For garment contact the GPU uses a barycentrically rasterized 2 mm rear
surface chart of the evaluated triangles, with surface velocities. This is
a predictor, **not** a general 3D mesh SDF. Folds, thin clothing and trim
need the second pass. `follow` reconstructs each free child, projects against
actual oriented triangle planes at bounded chord length, and resolves
remaining continuous impacts on both sides of a time interval. It distributes
the correction over neighbouring material edges. Certification uses a
broad-phase swept chart, separating planes, f64 segment/triangle closest
features and conservative time subdivision. It includes every released
chord and a 60 µm contact radius. A frame subset or stride greater than 1
is diagnostic only. An unresolved interval or penetration blocks publication
of the sparse slide stream. Costs of setup, readback, frame conversion and
dense audit are separate. Validity is limited to the recorded linear
intervals, supported rear chart and control chords, not arbitrary cuts,
motion-blurred Catmull–Rom surfaces, mutual fibre collisions or a two-way
garment reaction.

- `take.pc2`: 32-byte `POINTCACHE2` header, then little-endian f32 XYZ
  offsets for guide `g`, point `i` in slot `g*(segments+1)+i`. Frame-major.
  Divide by uniform scale after returning to head space.
- `take.frames.pc2`: three XYZ columns per edge of `R_now R_bindᵀ`.
  Rotate the actual **child rest edge**, preserve its length, integrate at
  fixed material addresses and add the release point. A rigid motion must
  rotate transverse detail. `take.pc2.json` is the commit record, with
  packet/solver/stream digests, shape, clock and identity.
- `take.slide.idx`, `take.slide.pc2`, `take.slide.json`: the sparse
  point addresses and corresponding material-edge corrections. Slot zero
  is a permanent zero. Recheck the driver digest and the scene's take
  identity before applying. Re-export if the outfit geometry changes.
- `take.stats.json`: host `mean_ms`, `median_ms`, `p95_ms`, `p99_ms`,
  `peak_ms` and individual synchronous samples (validation of inputs,
  upload, grid and all passes, copy, queue synchronization, mapping,
  readback and finite check). The optional device timestamp span is only
  diagnostic; it excludes host latency. No Blender evaluation or rendering
  is in the guide clock. Use `bake file.json ...` without `--pc2` for
  measurement only. Read `qualified` even when not exporting.

## Verification

```sh
cargo test --locked --release -p ba-hair-gpu
cargo clippy --locked --release --all-targets -p ba-hair-gpu -- -D warnings
cargo test --locked --manifest-path tear/Cargo.toml --test pbt_hair_gpu
ba gpu run -- cargo test --locked --release -p ba-hair-gpu --test gpu_hair -- --ignored --nocapture
```

The Tear suite checks deterministic manufactured cases against independent
static/analytic references. The separate hardware suite must actually be
invoked to exercise the WGSL path. Check the stored actor on its final action,
including all UV-valid flags, the material join, the part in a neutral ID
pass, the temple contours, both raw and guided images, and the decoded cache
after reopening.

References: [Ponytail equilibrium](https://arxiv.org/abs/1204.0371),
[XPBD](https://doi.org/10.1145/2994258.2994272),
[Cosserat rods](https://animation.rwth-aachen.de/media/papers/2016-SCA-Cosserat-Rods.pdf),
[Direct stiff-rod solve](https://doi.org/10.1111/cgf.13326),
[Physically guided interpolation](https://cms-media.roblox.com/assets/real-time-physically-guided-hair-interpolation.pdf).
