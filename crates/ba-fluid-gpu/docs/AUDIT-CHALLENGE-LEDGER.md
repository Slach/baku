# Fluid audit challenge · 5f7f41b5

Compared the audit's `019433ee` to the fetched base: no changes in the audited fluid paths.
All numbers below are new measurements or explicit counterexamples evaluated against this base.
**PROVEN** means the stated defect or dead work exists, not that every remedy is approved.
**VISUAL-CHANGE-DEFERRED** means the mechanism checks out but changing its output needs review.
**DISPROVEN** applies only to the precise claim in the row. A source proof is not a timed GPU test.

## Defects

| ID | Verdict | Independent check, scope and decision |
|---|---|---|
| BUG-01 | VISUAL-CHANGE-DEFERRED | Ran the real `measure_mac_pressure_wave_residual` path with all walls closed, 24 iterations and λ=64: residual/input 2.843294, 2.793369, 2.769557 on 64³, 128³ and 256³ Vulkan. Not a gradient sign error or proof of energy growth. VIS-03. |
| BUG-02 | VISUAL-CHANGE-DEFERRED | Replayed `whitewater.js` through `emit_particles`, not the nominal count formula. The lowered stub delivers 1,872 lots of 1.25³/5 mm³ per tick, 108.225 vs 28.256 mL/s by flux. The one-shot beer fills must not change. VIS-01. |
| BUG-03 | VISUAL-CHANGE-DEFERRED | Injected 1,000 Pa across a 0.2h slab between cells 4/5, h=.01, dt=.001. GPU returned −.09433963 m/s for the default 1,060 kg/m³; shared aperture test returned zero. Together with 04 this changed production trajectories, so kept out. |
| BUG-04 | VISUAL-CHANGE-DEFERRED | Two equal lots, 10/s, gravity and projection off. One real GPU step [0,1023] → [168,855]; blocking the zero aperture restores [0,1023]. Global checks alone miss the transfer. A face check does not solve arbitrary subcell segment occlusion. |
| BUG-05 | VISUAL-CHANGE-DEFERRED | Replayed post-drift F28 on 14+ film cells using integer multiply with wrapping. Amber 48,924 films / 1,453 eligible / 36 winners; plunge 73,339 / 2,253 / 34. Priority zero loses `atomicMax`; the short-range force sign is correct. VIS-05. |
| BUG-06 | VISUAL-CHANGE-DEFERRED | At 64/s × 1/32 s a phase addition of 131,072 requests one birth, stores the original low word and reports no pool rejection. At 122 Hz a double wrap from this cap is impossible. |
| BUG-07 | VISUAL-CHANGE-DEFERRED | For [1,1,.875,.125,0], .625/.4375 gives crest 1.428571. The first plateau normal difference gives −.0045 m/s before projection at h=dt=.001, σ=.072, ρ=1000. A calm plane still fails the kinetic gate. VIS-04. |
| BUG-08 | PROVEN | Re-baked F28: 32 latte, 15 amber and 122 plunge vertices older than elapsed +10 ms. Bound the exported mean to [0,min(elapsed,60)] after gathering; this fixes impossible ages, not all low-weight rounding bias. |
| BUG-09 | VISUAL-CHANGE-DEFERRED | Recomputed `min(1,L/(rs))` from F31 plunge metadata and physical velocity. 413/4,319 clipped; 29.035% mean loss among clipped proxies. Widening them changes visible silhouettes, not fluid mass. |
| BUG-10 | VISUAL-CHANGE-DEFERRED | `voxel_size()` takes max pitch; at 32³ over (.16,.32,.32) pressure spans .32 in X vs .16 for particles. Fog .4 vs .8 mm. Rejecting this now also rejects some existing presets. |
| BUG-11 | VISUAL-CHANGE-DEFERRED | Summing all rows cancels interior pair flux. At 32³, 1.20 occupancy, h=.01, dt=.001, the nonzero compression contribution has magnitude 970.854 before pressure scaling. A gauge alone cannot fix it. |
| BUG-12 | VISUAL-CHANGE-DEFERRED | Re-evaluated the harmonic rise formula at 130 µm: 16.462 vs 1.348 mm/s for espresso/milk before the 5 mm/s floor. Whitewater reads one carrier uniform, not the mixing tail. |
| BUG-13 | VISUAL-CHANGE-DEFERRED | Iterated float32 decode/advance/round 4,096 times at L=4 m, speed .005001068, 1/4096 s. Code 262144 never moved. Per-axis dead zone 7.8125 mm/s; not the same threshold at cup scale. |
| BUG-14 | VISUAL-CHANGE-DEFERRED | With mask 2 only, `(mask & 7)!=0` still accepts invalid U. Unit plug over 1 cm yields false −50/s and μ .17009 instead of 18.0858 Pa·s under the audited law. |
| BUG-15 | VISUAL-CHANGE-DEFERRED | At matching wind and velocity 1 m/s, spray drag is zero while grid wind kick is .01 m/s after .01 s. Changing units changes nonzero-wind scenes. |
| BUG-16 | VISUAL-CHANGE-DEFERRED | Re-evaluated the two floors at h=[1,.2,.1,.05] mm and 4 ppc. P2G parcel ratios [.25,.25,1,8], 2× surface ratios [2,2,.25,.03125]. Not active on the three examples. |
| BUG-17 | PROVEN | Non-band append tests the prefix, never the active count. One marker leaving open Z still occupies slot 0. Recycling alters identities and subsequent birth sequences; hold for an explicit lifecycle policy. |
| BUG-18 | PROVEN | 324×110592×60 = 2,149,908,480 → signed −2,145,058,816, yielding −59.86465 m/s. Pathological input, not a normal budget. No silent saturation or changed atomic operands in this patch. |
| BUG-19 | VISUAL-CHANGE-DEFERRED | At a cell centre with sentinel −10⁶ and normal +Z the one-sided `a.w > dx+r` early-out is false. Projection is +10⁶+r before bounds. Simply ignoring it can leave a buried parcel. |
| BUG-20 | VISUAL-CHANGE-DEFERRED | Mesh `reference()` falls back to zero, while the CPU rasterizer uses `accel.centroid`. With centroid +X and spin +Z the difference is −Y m/s even with an explicit zero pivot. |
| BUG-21 | VISUAL-CHANGE-DEFERRED | Tube r=.1, R=.42 gives Jacobian bias 1.3125 inner / .80769 outer; `overlap` and `emitter` also choose different zero-g axes. A corrected CDF changes seeded positions. |
| BUG-22 | VISUAL-CHANGE-DEFERRED | Interior splat adds only weight; equal marker and interior weights halve reconstructed uniform velocity. The effect is visible only where this field reaches filtering or a crossing. |
| BUG-23 | VISUAL-CHANGE-DEFERRED | .95×32³=31,129.6 > 31³=29,791 available cubes. This proves an unreachable histogram target, not final mesh drift after displacement. |
| BUG-24 | PROVEN | At 256³ with 1M unsorted markers, V=524288, T=1048576, mixed/no foam, preflight 3027.35 MiB vs original simultaneous lower bound 3130.36. PERF-02 frees 256 MiB here. Kept conservative scale selection; no claim of a general combined budget fix. |
| BUG-25 | VISUAL-CHANGE-DEFERRED | Linear checkerboard amplification `1−.058×1.213e−7×552608²/384=−4.59489`. Mobility guard uses the optical flag; positivity and default yield are not a stability proof. |
| BUG-26 | VISUAL-CHANGE-DEFERRED | 419 requested ticks each, one tick free: reversing the two `atomicAdd` arrivals swaps the debit. Total accepted height is invariant. Proportional allocation changes donor motion. |
| BUG-27 | PROVEN | `step_frame` snapshots band totals before `step_with_colliders` debits marker mass. An accepted tick transfers `ρ du dv / 1048576` mass with no update to that snapshot. A complete post-debit ledger needs per-material accounting. |
| BUG-28 | VISUAL-CHANGE-DEFERRED | Summed the actual integer stencil over x²+y²≤9: .0099148291, −.338886 mL at δ=.14 and 8/512 m pitch. Normalizing at clipped walls changes the wave. |
| BUG-29 | PROVEN | `lake_reset_and_scheduled_sources`: disabled and future sources generated .14805236 m at F1; now zero. Only gate the legacy initialization; no new ongoing impact model. |
| BUG-30 | VISUAL-CHANGE-DEFERRED | Compared the capillary predict/integrate and wave entry points with ordinary Rusanov: no read of the supplied sponge coefficient. Adding damping changes returns. |
| BUG-31 | VISUAL-CHANGE-DEFERRED | Zero padding at both ends of the mantle gives two crossings, total .05/(11/16)=.072727 texels or .4727 mm at 6.5 mm pitch. Wrapping deposition alone cannot weld skirts. |
| BUG-32 | VISUAL-CHANGE-DEFERRED | Horizontal cylinder axis perpendicular to g gives `g_v=0`; `g_u` forced zero. At its side the actual circumferential component is ±g. |
| BUG-33 | PROVEN | `reset` left both optional solvers and cumulative summary alive. Recreate the sheet solvers lazily and clear totals; `lake_reset_and_scheduled_sources` compares first and replayed crests. |
| BUG-34 | PROVEN | Traced [populated,empty] through the Last accumulator: the second `continue` retained the first entry. Replace a populated entry with the empty sample at its actual time. Never-populated layers still do not claim unrelated objects. |
| BUG-35 | PROVEN | An isolated straight blood jet produced zero records, so it was not a valid reproduction. Two opposed arterial jets produced [0,275,1543,4320,7569,10583,12810] drops. Old `embedded_spray` was false; `ballistic_no_mesh_round_trip` now seeks all seven backwards. |
| BUG-36 | PROVEN | Identical enabled master, disabled foam and 80k slots give 1,920,000 vs 0 resident bytes when only the preset tag changes. This is also the documented intentional arterial exception. Changing raw custom policy would change existing renders. |
| BUG-37 | VISUAL-CHANGE-DEFERRED | At 120 Hz and scale 2 a .01 m displacement means .6 m/s physically vs 1.2 in playback; clustering uses fps without scale. All three reviewed takes use scale 1. |
| BUG-38 | PROVEN | 4096×2048 and 4096² need 65536 and 131072 groups. Split across Y and flatten in every consumer. Also flatten secondary launches including vacancy group and stride; 10M needs 156250 groups before tiling. |
| BUG-39 | VISUAL-CHANGE-DEFERRED | Signed unit −Z extents become EPS before projection onto −Z, vs +1 m for +Z at R=.25. Correcting the footprint changes gas frames. |
| BUG-40 | VISUAL-CHANGE-DEFERRED | With half-cell translation and a unit impulse, old-field reverse sample returns 1, leaving .5. Reverse interpolation of the predictor returns .5 and yields .75. A stored predictor changes diffusion. |
| BUG-41 | VISUAL-CHANGE-DEFERRED | Interior centred D and G have stride two: `1−cos²(π/4)=.5` of the four-cell divergence remains even with exact nearest-neighbour Poisson. This is not the liquid MAC operator. |
| BUG-42 | PROVEN | Shared sparse clear/compact test: overflow→valid corner gave `(27,6)→(8,6)` before, `(27,6)→(8,2)` after. Clear only the active-set overflow bit on rebuild; retain unrelated bit 1. |
| BUG-43 | PROVEN | Coupled mesh+VDB with only `vdb_dir` makes root None, defeating the manifest check. Reject this ambiguous `overwrite:false` case before GPU admission or file creation. |
| BUG-44 | VISUAL-CHANGE-DEFERRED | `smooth_normals` occurs only in the field and default. CPU fallback and GPU expansion constants differ (.94875 vs .92625 gain at λ=.5 even with equal weights). Neither is an invisible change. |
| BUG-45 | PROVEN | A normal 0x3f800000 near a corner marked eight bricks with bit 0 clear. Same GPU counter test now reports zero. A live normal 0x3f800001 still marks eight. No denormal assumption needed. |

## Performance challenge

`PROVEN` distinguishes removal of work from actual timing. No isolated speedup is inferred by summing estimates. Unbuilt experiments have no timing credit.

| ID | Verdict | Check and disposition |
|---|---|---|
| PERF-01 | PROVEN | One key normalizes the same quaternion and has no derivative for all times; `to_gpu_prim` already samples it. Bake once when dirty; any multi-key rig keeps the animated path. Twelve-panel matched state test below. |
| PERF-02 | PROVEN | Pressure binding 7 now borrows exactly 16N bytes after viscosity, before whitewater. G2P pair keys start at 32F. No pressure pass also binds the scratch as writable MAC words. −10 MiB measured here; −256/500 MiB at 256³/320³ by allocation size, not measured speed. |
| PERF-03 | PROVEN | Old `view.to_vec()` then typed `to_vec()` copied 48,000,000 bytes for 1M slots. Visit mapped words in slot order and release before unmap. Same 108 binary spray frames and companions. No speculative overlap or feedback delay. |
| PERF-04 | PROVEN | F28 milk 984 live: compact 27,552 vs 6,720,000 bytes. No proof a prefix scan + second dispatch wins on unified memory. Not shipped. |
| PERF-05 | PROVEN | F28 amber 368,373×48+24 = 17,681,928 bytes before companion. A streaming writer can remove assembly, but disk savings and failure semantics have not been tested. Not shipped. |
| PERF-06 | PROVEN | Dense gas passes consume no sparse membership. Build once from the final scalar front, coupled to current-set overflow (42). Coordinate-keyed field comparison below. |
| PERF-07 | PROVEN | Intermediate `incoming→volume` exchanges retained; `depth_a` has no reader until final erosion. Non-final commit omits two scalar reads and one store. |
| PERF-08 | PROVEN | Under single phase the normalized occupancy reader selects lane 6. Skip lane 7 scatter in both producers, keep mixed words and elections. No hypothesized local reduction speedup credited. |
| PERF-09 | PROVEN | Zero rows in a completely empty tile are dead, but its pressure halo is not. No net win established after adding predicates; leave it alone. |
| PERF-10 | DISPROVEN | As a speedup for these three examples: all force the band, bypassing the sort. The unbanded comparator-count claim is valid (1+78+12=91 global steps); no unbanded timing, no change. |
| PERF-11 | PROVEN | Skip moment passes when `kr≤1.01` because the sole PCA reader requires `kr>1.01`. No default credit at kr=3. Shared axial rereads and indirect page dispatch left pending boundary/overflow parity. |
| PERF-12 | PROVEN | AB,BC,CA share three endpoints; duplicate source references exist. A compiler may already reuse loads. No measured gain or ring equivalence; not shipped. |
| PERF-13 | PROVEN | History consumes three words per even-padded site, not eight. Both stencil users remapped and clear reduced by 13,629,440 bytes at 88³. No permanent memory credit. |
| PERF-14 | PROVEN | Pin initialization still runs once; omit only the subsequent particle-free deposit clear. Wet-buffer swapping and 2D read caching require additional lifetime tests and remain pending. |
| PERF-15 | PROVEN | Consumer uses 6/8 lanes. 4,096 bricks ×512×8 bytes = 16 MiB transient per copy. Combined staging could raise peak memory. Not shipped. |
| PERF-16 | PROVEN | With no enabled triangle the CPU band cannot contribute. Skip the rasterizer, retain primitive validation, invalidation and dirty GPU voxelization. Cold host allocation only. |
| PERF-17 | DISPROVEN | As a hidden active foam cost for disabled water. No pool or secondary dispatch, no foam track. Skip unused group arithmetic; no credit for removing the primary phase word, ballistic blood or legacy attributes. |

The remaining visual proposals (07–20) need separate source-state or reference controls. Sheet recovery, fairing and topology (07/08/15) must use identical pre-MC data, not a `.bfluid` restart. Stress, barrier, two-fluid and transfer changes (09–11/13) alter momentum or connectivity. Dry films, ripples and optical paths (12/14/18/19) need thickness/path or transported-history calibration. Runoff and plate changes (16/17) affect other solvers. Export occupancy is not a simulation mask (20).

## Merge gate

Built release probes from `5f7f41b5` and this change on the same two machines. Run the full GPU suite with `cargo test --release --locked -p ba-fluid-gpu -- --include-ignored --test-threads=1 --nocapture`; the new `tests/audit.rs` also ran red on the original. Tear `mbt_fluid_gpu` and `pbt_fluid_gpu` and the fluid command tests passed on each platform. Workspace and Tear formatting and strict all-target Clippy passed including Windows GNU cross-Clippy. The MCP result is unchanged (52,148 bytes).

Tank protocol: 128×64×80, h=.005, 120 Hz, 1.7M primary slots, narrow band, six surface ppc, two jets, 480k secondary cap, bubble limit .45 mm, 65/s trapping. Median of four alternating A/B then B/A run means, frames 5–52. `solve` includes host submission and feedback, `secondary` is **inside** solve (separate timestamp build splitting the secondary half of shared drift), `mesh` is extract time, `export` is pool read + validation and in-memory encoding. All in ms/frame; MiB is peak accounted live solver buffers. The third fixture adds twelve one-key panels. No summation of isolated cost hypotheses.

| GPU | mode | solve A→B | secondary A→B | mesh A→B | export A→B | MiB A→B |
|---|---|---|---|---|---|---|
| Vulkan 5090 | off | 25.257→23.728 | 0→0 | 54.873→53.246 | 0→0 | 493.88→483.88 |
| Vulkan 5090 | on | 26.443→24.939 | .872→.875 | 47.827→45.515 | 27.687→15.883 | 504.87→494.87 |
| Vulkan 5090 | on + panels | 32.924→30.021 | — | 80.863→68.629 | 27.796→15.041 | 505.20→495.20 |
| Metal M5 Max | off | 31.707→31.090 | 0→0 | 15.162→14.994 | 0→0 | 493.88→483.88 |
| Metal M5 Max | on | 35.950→35.223 | 2.778→2.663 | 15.516→15.621 | 5.587→3.235 | 504.87→494.87 |
| Metal M5 Max | on + panels | 46.878→44.761 | — | 30.321→30.444 | 5.806→3.204 | 505.20→495.20 |

* State gate: in separate hash runs, concatenated raw primary readbacks and ordered spray BFLD bytes matched through all 52 frames in all six pairs (BLAKE3 prefixes Vulkan off/on/walls `1e3461e2`, `3a233742`, `5ea86d2a`; Metal `89745d0b`, `3edf6e23`, `1a8dfc7f`). No speed claim for individual changes below noise: in particular Vulkan secondary +.003 and Metal on mesh +.105 ms. Do not compare mesh timings across differently loaded hosts.
* Gas: 144×144×168 smoke, four substeps, 16 frames, discard four, four alternating pairs. Median 12.232→12.143 ms; identical coordinate-sorted density, temperature, flame and XYZ velocity (`6a19692ae582a479…`). Small 72×72×84 single run 2.277→2.437 ms; no general speedup guarantee. Negative/positive Z injection summed 0 vs 3.131225. 4096×2048 film GPU step completed; open-top single-slot test read inactive then refused append with needed 2/capacity 1.
* Image gate: rebaked 36 frames each of latte/amber/plunge, same seeds and scales, then rendered F28, 1920×1080, Cycles OptiX 48 spp. All 108 spray payloads and their scalar companions identical. Liquid vertex/triangle counts, sorted velocity keys and oriented triangle multisets keyed by velocity matched; keys need not be unique. Do not compare raw MC bytes: append order and floating mesh finishing vary even between unmodified runs. Mean absolute 8-bit RGB difference (A vs B) .000218/.044985/.241187, versus .000109/.038248/.242961 on a second A bake. With **identical** A caches, A vs B was .000051/.000682/.000154 levels. No visible degradation in the locked triptych; not a claim of pixel identity.
* Rejected candidate: enabling the 03/04 aperture fixes together changed matched spray counts, and F28 RGB MAE jumped to 3.485 latte and 6.077 amber. Real errors, real visual changes. Keep them separate.
