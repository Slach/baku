# Cinema foam: where the white comes from

**Decision:** keep the liquid solver and `.bfluid` records authoritative. Use real
moving neighbours to organize the film. Render unresolved scattering, floating
interfaces and closed droplets differently. No texture generates bubble outlines.

This is the decision record from 25 parallel research tracks, grouped five at a
time. The papers describe different regimes. Public artist posts inform what to
test; their particle counts and timings aren't hardware requirements. No public
source establishes a general-purpose Wētā, ILM or Houdini kernel.

## 1–5 · Where to entrain air

- [Ihmsen et al., CGI 2012](https://cg.informatik.uni-freiburg.de/publications/2012_CGI_sprayFoamBubbles.pdf)
  use *diffuse material* for the air/liquid mixture, not diffuse reflection.
  [Takahashi et al.](https://doi.org/10.1111/1467-8659.00686) connect curvature,
  re-entry, surface transport and age. [Bender et al.](https://animation.rwth-aachen.de/publication/0560/)
  and the [SPlisHSPlasH implementation](https://github.com/InteractiveComputerGraphics/SPlisHSPlasH/blob/master/Tools/FoamGenerator/main.cpp)
  motivate a vortical source. Keep V5's fixed-point event accumulation,
  compression, impulse, curl, Weber-gated crest and **relative** edge shear in
  `liquid_g2p.wgsl`. Sampling world speed alone would foam a translating surface.
- [SideFX's solver](https://www.sidefx.com/docs/houdini/nodes/dop/whitewatersolver.html)
  separates density control, tensile repulsion and *repellants*. Attraction alone
  tends to build clots. A sparse moving population that pushes films away opens
  clearings; advection then draws out their margins. The force law below is our
  approximation, not a reproduction of their constraint iterations.
- [Vella & Mahadevan](https://people.maths.ox.ac.uk/vella/Vella2005.pdf) explain
  attraction through meniscus deformation. The capillary length in water is
  about 2.7 mm. A 5 mm tank grid doesn't resolve contact angles. Keep edge
  production, longer-lived wet films and swept solid contact; don't claim a
  resolved meniscus from a wall mask.

## 6–10 · What should reach Cycles?

[FLIP Fluids](https://flipfluids.com/updated-to-version-1-8-0/) moved toward
point-cloud rendering. Its developer's [Blender Artists comparison](https://blenderartists.org/t/flip-fluids-addon-a-liquid-fluid-simulation-tool-for-blender/702503/1202)
favours points over instancing at scale. [Artists on odforce](https://forums.odforce.net/topic/42400-question-about-increasing-whitewater-quality/)
also stress the relationship between sampling and particle size. Neither finding
makes a single glossy sphere the right primitive for every regime.
[SideFX post-processing](https://www.sidefx.com/docs/houdini/nodes/sop/whitewaterpostprocess.html)
explicitly distinguishes fog, particles and meshes.

[Wētā's Pahi](https://www.wetafx.co.nz/assets/Uploads/PDFs/2023-Pahi-A-unified-water-pipeline-and-toolset.pdf)
combines multiple solvers. Disney's [Crashing Waves](https://media.disneyanimation.com/uploads/production/publication_asset/164/asset/Moana_Crashing_Waves.pdf)
even used Voronoi detail at production scale. Its success at ocean scale doesn't
justify visible cell boundaries on a macro shot. [ILM's volumetric up-res](https://doi.org/10.1145/3721239.3734123)
is not evidence for a particular whitewater force. Keep primary motion legible
and evaluate contact, breaking sheets and immersed bubbles separately.

## 11–15 · Follow the material

[Guided Bubbles and Wet Foam](https://alexey.stomakhin.com/research/siggraph2022_whitewater.pdf)
constrains foam to the moving water manifold. Here `interface_sample` interpolates
the current eight volume fractions and their analytic gradient. A bounded
normal drift toward 0.42 occupancy corrects slip; project neighbour forces onto
the local tangent plane, including on a vertical sheet. This is a soft lock,
not Newton projection, two-way SPH or exact incompressibility. Deep air rises
under the existing drag law; occupancy hysteresis changes state without
allocating a new identity. The swept drift still runs once per substep.

[Deane & Stokes](https://pdodds.w3.uvm.edu/files/papers/others/2002/deane2002.pdf)
report two size regimes for freshly entrained air. Sample a continuous number
density proportional to `(r/k)^−1.5` below `k` and `(r/k)^−(10/3)` above it.
In units of `k`, the integrals are `2(√(k/lo)−1)` and
`3/7 (1−(k/hi)^(7/3))`. Invert the appropriate piece, with the knee at
`min(1 mm, hi)`. `hi` respects the recipe, 0.36 cell and whitewater maximum;
`lo` is the smaller of 0.15 mm and 0.22 `hi`. Spray keeps its smaller,
strain-biased inverse-square spectrum. The simulated units are metres.

A [two-phase flow map](https://advances.realtimerendering.com/s2010/Vlachos-Waterflow(SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course).pdf)
still drives small carrier ripples. It no longer controls foam. The slot stores
position, velocity, lifetime, birth time and radius across frames. Projected
area and remaining life drive a low-frequency coverage field. Aged real foam
also [coarsens under shear](https://pmc.ncbi.nlm.nih.gov/articles/PMC10015626/);
we don't simulate gas diffusion or surfactant chemistry.

## 16–20 · Bounded neighbour work and binary transport

The [fixed-radius search literature](https://ramakarl.com/pdfs/2014_Hoetzlein_FastFixedRadius_Neighbors.pdf)
favours a direct grid in a bounded domain. A sorted list gives exact neighbours
but adds a scan, scatter, scratch and a potentially unbounded dense-cell walk.
Instead, after G2P and phase exchange, reuse eight spent MAC words per cell:

1. Clear, then elect seven representatives per cell and one void seed with
   `atomicMax`. Each word snapshots three 7-bit offsets, 6-bit contact radius
   and 5-bit priority. Slot hashing makes the election independent of dispatch
   order. Roughly one slot in 32 can seed a clearing. No live neighbour state
   is read while another invocation writes it.
2. Examine at most 27 cells; reject distant boxes, self (half a quantization
   step per axis), and offsets well across the sheet. Repel overlapping radii,
   attract within 0.7 cell and push outwards around a seed within one cell.
   Limit drift before relaxation. These are visual tuning constants.
3. Keep the existing capacity and free-list policy. Dense cells saturate by
   sampling, not by allocating more memory. There is no wall-clock feedback
   or automatic hardware-dependent change in the simulated population.
   `clumping:0` skips both preparation dispatches. Either master switch off
   removes the whole secondary pipeline, pool, sidecar and managed foam nodes.
   A non-foamed mixture still pays for its own mixing fields.
4. Keep 48-byte binary records and bulk POINT attributes. No particle JSON,
   triangle expansion or volume cache duplication. Readback still maps the
   reserved pool before host compaction. The separate [WebGPU timestamp](https://www.w3.org/TR/webgpu/#timestamp)
   probe times clear, deposit, kick and spawn together, not the shared drift.

## 21–25 · Optics and a falsifiable review

`ba-commands` builds an ordinary Geometry Nodes graph at playback. The mesh is
a loose-vertex cache carrier. **Mesh to Points** emits native Cycles points for
kind 1. The [Cycles point intersection code](https://github.com/blender/blender/blob/main/intern/cycles/kernel/geom/point_intersect.h)
is a reason not to depend on a second exit hit. Mix clear throughput with a
Fresnel-weighted wet film and a radius-dependent interference thickness.
**Points to Volume** also builds a transient sparse OpenVDB density grid from
the films. Use Volume Info → Volume Scatter, anisotropy 0.36, with extinction
scaled by voxel pitch. This is an evaluated volume, not an exported `.vdb`
file. The directional scattering and opacity gains are art controls, not
measurements of [foam transport](https://opg.optica.org/abstract.cfm?uri=ao-40-24-4210).

Keep closed, smooth instances for refracting submerged cavities (`1 / IOR`)
and velocity-aligned, volume-preserving spray. The relative IOR approximates a
single liquid/air boundary, not a nested-medium priority stack. The carrier
provides path-length absorption. Preserve the caller's renderer settings:
for the tank review use 18 total, 14 transmission, 16 transparent, 4 volume,
5 glossy and 2 diffuse bounces. [Cycles light paths](https://docs.blender.org/manual/en/latest/render/cycles/render_settings/light_paths.html)
distinguish straight transparency from refraction. [Disney's account](https://blog.yiningkarlli.com/2019/11/froz2.html)
highlights the importance of high-order scattering, not a universal bounce count.

Review native crops, including the gaps between particles. Watch for isolated
discs, intersecting films, opaque cores, frame flicker and submerged bubbles
that read as solid beads. Actual [espresso crema](https://pmc.ncbi.nlm.nih.gov/articles/PMC3140933/)
is much finer than the tank markers. A coffee-coloured milk shot tests shading,
not calibrated crema. Blood presets likewise don't solve spectral transport.

## Measurement record · 2026-12-15

Base `a5f57649` (#238). The isolated probe applies the two candidate WGSL files
to the base solver; the host solver, primary shaders and dispatch code are
identical. Playback and the no-mesh track-selection fix aren't in the timed
path. Release build, two impacting jets, 128 × 64 × 80, 120 Hz, narrow band,
1.7M primary slots and 480k secondary slots. Four warm-ups, then 48 samples.
Off: six alternating AB/BA pairs, mean and median of run means. On: one normal
run and one separately instrumented run per device. All entries below are ms
per simulated frame. The timestamp probe splits out a compute pass for every
substep and sums GPU times. **Secondary is part of solve**, not additional.
Export = host readback, filtering, validation and binary spray encoding, excluding
disk, liquid meshing and Blender. Cycles uses the same saved F24 scene on both
devices (1920 × 1080, 26 samples). The benchmark and beauty recipes differ.

| Device | Off mean: base → branch | Off median: base → branch | On solve | Secondary | Export | Peak records | Cycles ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| RTX 5090 Vulkan / OptiX | 23.379 → 23.357 | 23.343 → 23.370 | 26.322 | 2.660 | 11.622 | 409,473 | 8,804.96 |
| M5 Max Metal | 60.954 → 59.212 | 56.670 → 57.213 | 55.197 | 11.121 | 3.406 | 411,868 | 79,021.83 |

For the last 12 frames, mean live records / secondary pass: 405,629 / 3.572 ms
on Vulkan and 409,402 / 12.253 ms on Metal. Peak solver + mesher buffer
accounting on both devices: 493.880 MiB off for both revisions, 515.852 MiB
on (480,000 × 48 bytes more). This is not process or renderer residency.
The RTX paired test reserved both team GPU slots. The Mac was shared with
other workloads. Timing differences include scheduling noise; neither the
slightly lower means nor the slightly higher medians establish a speed change.
The zero-work claim is structural: no secondary dispatches or additional
buffers when off. Exact equality of wall times isn't a meaningful invariant.

The [review gallery](http://192.168.178.145:8092/ba-fluid-v5/v52/) includes
per-frame data, additional concurrent Mac trials, unscaled crops and a reel.
At F24 the water take has 112,062 floating films, 31,343 submerged bubbles
and 8,342 spray records. The new geometry removes painted cellular patterns.
Overlapping spheres, weak contrast at wet edges and an unusually dense
underwater plume are still visible at 1:1.
