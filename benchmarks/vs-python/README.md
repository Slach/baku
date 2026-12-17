# Stock Blender + Python vs Baku 0.7.4: measured head-to-head

Run on 17 Dec 2026 on one Mac (M4 Pro, 48 GB, macOS, Metal). Everything below was run; nothing is estimated.
Every script is in `scripts/`. The raw logs are not in the repository; file names like `logs/C_run.log` below refer to them.

## Setup

| | |
|---|---|
| Arm 1, **batch** | `/opt/homebrew/bin/blender -b file.blend --python-exit-code 1 --python script.py`, Blender 5.3.0 (hash 02f0899d78e3), a fresh process per script |
| Arm 2, **warm worker** | one `blender -b file.blend --python scripts/worker.py` (52 lines of code); the harness keeps a TCP socket open and sends code to `exec`; replies carry stdout, a JSON result and the traceback |
| Arm 3, **Baku** | `ba 0.7.4 (61a78b8 2026-12-16)` installed to a temp prefix with its own `BAKU_RUNTIME_DIR`; driven through the CLI (`ba --session h2h-* script file.js --root DIR`), one process spawn per call |
| Scenes | `mushroom.blend` copy: 37 objects, **107,648** evaluated triangles. `heavy.blend`: same scene with +1 Subsurf level on the toy, **421,376** evaluated triangles (file is still 1.3 MB). `heavy_applied.blend` (B only): the same 421,376 triangles as real mesh data, 15.0 MB |
| Timing | wall time on the caller's clock (Python `perf_counter` around the subprocess or socket round trip); arms alternate inside every round and the order rotates |

Notes that affect how to read the numbers:

- Stock Blender 5.3.0 opened the Baku-saved `mushroom.blend` cleanly: no warnings, 37 objects, engine CYCLES, device GPU (`logs/00_stock_open_mushroom.log`). The file reports version (5, 3, 31).
- The stock arms use this user's Blender preferences: Cycles device METAL with the GPU enabled, and a "BlenderMCP" add-on that loads on every start. An empty `blender -b` launch costs 576 ms median with these preferences, 502 ms with `--factory-startup` (n=8, `logs/C_startup_floor.json`).
- `--python-exit-code 1` only works when it comes **before** `--python`. Placed after, or omitted, a script that raises exits 0 (measured: exit 1 / 0 / 0).
- Baku was driven by CLI only. Its MCP transport was not measured. A warm `ba session.ping` costs 5.2 ms; the worker's no-op round trip costs 0.2 ms.
- With `BAKU_RUNTIME_DIR` set, Baku still used machine-wide GPU slot files in `~/.baku` (`"lock":"~/.baku/gpu-slot-1.lock"`).

---

## A. Writes that silently do nothing

Small test scene built by stock Blender (`scripts/a_setup.py`), reopened before every case. n=1 per cell (deterministic). "Told" means the caller received a non-zero exit, an error or a warning.

| Case | Batch Python | Warm worker | Baku | Value in the scene afterwards |
|---|---|---|---|---|
| 1. `default_value` on a linked socket | exit 0, nothing | ok, nothing | **exit 1, told** | Python: `default_value` becomes (1,0,0,1), shader still uses the link (0,0.5,0,1). Baku: unchanged |
| 2. Principled Roughness = 99 | exit 0, nothing | ok, nothing | exit 0, nothing | 99.0 stored in all three. Renders byte-identical to 1.0 in stock Cycles |
| 3. `location.x = NaN` | exit 0, nothing | ok, nothing | **exit 1, told** | Python: `nan`, and `matrix_world` translation is `nan`. Baku: unchanged |
| 4. write a driven property | exit 0, nothing | ok, nothing | **exit 1, told** | Python: reads 5.0, back to 2.0 after `view_layer.update()`. Baku: unchanged |
| 5a. unkeyed write to an animated property, frame changed **in the same script** | exit 0, nothing | ok, nothing | exit 0, **no warning** | 7.0, then 0.0145 after `frame_set(2)` in all three |
| 5b. same write, no frame change in that script | exit 0, nothing | ok, nothing | exit 0, **warning** | 7.0 held in all three (lost at the next frame change) |
| 6. `ob.locaton = ...` | **exit 1, told** | **error, told** | **exit 1, told** | unchanged in all three |
| 7. write to an object linked from a library | exit 0, nothing | ok, nothing | **exit 1, told** | Python: 4.0 in memory (`is_editable` False). Baku: unchanged |
| 8. rename to a taken name | exit 0, nothing | ok, nothing | exit 0, no warning | `'Target.001'` in all three (Baku's result lists `added_names:["Target.001"]`) |
| 9. Subsurf `levels = 50` | exit 0, nothing | ok, nothing | **exit 1, told** | Python: clamped to 11. Baku: unchanged (1) |
| 10. vertex write through `ob.data` in Edit Mode | exit 0, nothing | ok, nothing | exit 0, nothing | lost on leaving Edit Mode in all three (-0.5) |
| 11. write to the evaluated copy | exit 0, nothing | ok, nothing | exit 0, nothing | lost at the next evaluation in all three |
| 12. read `matrix_world` right after writing `location` | stale 0.0 | stale 0.0 | stale 0.0 | correct after `view_layer.update()` in all three |

Verbatim, Baku (the CLI prints this JSON on stderr; paths shortened):

- Case 1: `"code":"SCRIPT_ERROR" ... "message":".../a01_linked_socket.js:3:1: Error: NodeSocketColor.default_value: socket 'Base Color' of node 'Principled BSDF' in node tree 'Shader Nodetree' is linked from 'Tint'.Color; disconnect the link to set the default value"`, `"rolled_back":true`
- Case 3: `Error: Object.location: value nan is not finite`
- Case 4: `Error: Object.location is driven on Object 'Driven' (data_path 'location', index 1), expression 'var + 2', var 'var' <- Object 'Box'; remove or mute the driver before setting it`
- Case 5b: `"warnings":["Object 'Anim' location[2] (action 'AnimAction'): an F-curve animates it; the written value holds until the next frame change evaluates the F-curve again (keyframe_insert() keeps it)"]`
- Case 6: `TypeError: 'Object' object has no attribute 'locaton' (did you mean 'location'? A new name this close to a property name is refused: it would silently become an ID property)`
- Case 7: `Error: Object.location is read-only`
- Case 9: `Error: SubsurfModifier.levels: value 50 outside valid range [0, 11]`

Verbatim, Python: cases 1–5, 7–12 print only the script's own `AFTER_WRITE` lines. Case 6: `AttributeError: 'Object' object has no attribute 'locaton'. Did you mean: 'location'?`

Baku's documented error codes, checked by catching each error inside a script (`scripts/a_error_codes.js`, `logs/A_baku_error_codes.log`):

| Guide claim | Result |
|---|---|
| `RNA_LINKED` (linked socket) | **Confirmed**: `e.code === "RNA_LINKED"` |
| `RNA_LINKED` ("or data") | **Not as written**: a write to library-linked data is refused with `RNA_READ_ONLY`, "Object.location is read-only" |
| `RNA_DRIVEN` | **Confirmed** |
| `RNA_RANGE` (clamped) | **Confirmed where Blender clamps**: Subsurf levels 50, `cycles.samples = 0`, `resolution_percentage = 0` (stock Python silently stores 11, 1, 1). **Refuted for the case asked**: Roughness 99 and -5 are accepted with no error or warning |
| `RNA_VALUE` (NaN, ±Inf) | **Confirmed** for NaN and Infinity (stock Python stores `nan` and 3.4028234663852886e+38) |
| warnings for unkeyed animated writes | **Confirmed only when the value is still held at the end of the run** (5b). When the same script changes frame and the value is already gone (5a), no warning is returned |
| codes reach the caller | **Partly**: the CLI error always has `"code":"SCRIPT_ERROR"`; `RNA_*` is only visible as `e.code` to a script that catches it. The caller gets the message text |

**What this shows.** Of the six mistakes specified, Baku stops three at write time with exit 1 (linked socket, NaN, driver) and Python stops none of those; all arms catch the typo. Baku also refuses clamped values, ±Inf and library-linked writes that Python accepts silently. A refused write rolls the whole script back.
**What it does not show.** Baku does not tell the caller about Roughness 99, an animated write followed by a frame change in the same script, a rename collision, Edit Mode vertex writes or writes to the evaluated copy; those are ties. n=1 per case on one small scene; other property types were not surveyed.

---

## B. A script that fails halfway

Each script adds five objects, sets the Magenta material's base colour to blue, overwrites `tex.png` and `notes.txt`, then throws (`scripts/b_fail.py`, `scripts/b_fail.js`). Scene: mushroom copy, 37 objects. Hashes are SHA-256, first 16 hex digits.

| After the failure | Batch | Warm worker | Baku |
|---|---|---|---|
| Caller got | exit 1, traceback `RuntimeError: deliberate failure after the edits` | `ok:false`, same traceback | exit 1, `SCRIPT_ERROR`, `"rolled_back":true`, `"files":{"restored":[".../tex.png",".../notes.txt"]}` |
| Live scene | none (process exited) | **42 objects** (`Extra0`…`Extra4` stay), material blue, image `Tex` present | **37 objects**, material original, no `Tex` |
| `tex.png` 4c7cf199404f6809 | **50e5a0ec45cd59bf** (overwritten) | **50e5a0ec45cd59bf** (overwritten) | 4c7cf199404f6809 (restored) |
| `notes.txt` a5043fcdf99dda63 | **ff27a9b8ca9c3019** (overwritten) | **ff27a9b8ca9c3019** (overwritten) | a5043fcdf99dda63 (restored) |
| `.blend` 948adb1762ac657d | unchanged | unchanged | unchanged |

Variants:

| Variant | What persisted |
|---|---|
| Batch, script saves then throws | `.blend` changed (5abb873c3abfe347), plus both files |
| Baku, `ba.session.save` then throw | Live scene rolled back to 37 objects; `tex.png` and `notes.txt` restored; **the `.blend` on disk changed** (732970bb95296b20) and holds 42 objects when opened in stock Blender. Error says `"saved":[".../b_scene.blend"]` and "Saved during the run, still holding its state". The session reports `is_dirty:false` although it no longer matches its file |
| Baku, `ba.render.frame` then throw | Scene and both files restored; **`b_render.png` stays on disk** |
| Baku, `bpy.ops.wm.obj_export` or `bpy.ops.wm.save_as_mainfile` over an existing file then throw (from E) | **Not restored**: only `ba.image.save`'s file is listed under `restored` (`logs/E_followup.log`) |

Rollback a competent engineer can add to the warm worker:

| Method | Works? | Verbatim / effect |
|---|---|---|
| `bpy.ops.ed.undo_push()` then `bpy.ops.ed.undo()` | **No** | push returns `{'FINISHED'}`; undo raises `RuntimeError: Operator bpy.ops.ed.undo.poll() failed, context is incorrect`; 42 objects remain |
| `bpy.ops.wm.revert_mainfile()` | Scene yes | back to 37 objects, but an earlier unsaved good edit is lost too (Spot0 x 0.0009 → -0.0091) |
| save a checkpoint `.blend` before each script, reopen it on failure | Scene yes | 37 objects and the unsaved good edit kept; `bpy.data.filepath` now points at the checkpoint file; references held in the worker namespace go stale |
| any of the above | Files no | `tex.png` and `notes.txt` stay overwritten in every case |

Cost on the heavier scenes, wall ms, median (p95), n=7 (`logs/B_cost_summary.json`):

| Step | heavy.blend (421k tris from Subsurf, 1.3 MB) | heavy_applied.blend (421k tris of mesh data, 15.0 MB) |
|---|---|---|
| Worker: `revert_mainfile` | 6.3 (13.3) | 6.8 (9.6) |
| Worker: checkpoint save, paid before **every** script | 3.2 (3.4) | 24.8 (44.7) |
| Worker: reopen checkpoint | 7.0 (8.6) | 8.1 (9.6) |
| Baku: whole failed `ba script` call, rollback included | 19.3 (32.5) | 33.1 (43.4) |
| Baku: same, tool-reported `ms` | 13.9 (26.9) | 27.6 (37.8) |
| Baku: `snapshot.save` / `snapshot.restore` | 8.4 (9.0) / 11.0 (11.1) | 26.7 (34.9) / 11.7 (11.8) |

**What this shows.** Baku's default is the only arm where a failed script leaves the scene and the files it wrote through `fs.write` and `image.save` as they were, verified by hash, at 19–33 ms per failed call. The warm worker can get scene rollback cheaply by saving and reopening a checkpoint (about 10 ms on the 1.3 MB file, about 33 ms on the 15 MB file), but in-process undo does not work headless and nothing restores files.
**What it does not show.** Baku's rollback does not cover a `.blend` saved during the run, renders, or files written by `bpy.ops` exporters. Rollback cost was measured on files up to 15 MB only; cost on production-size files is unknown. Follow-on re-evaluation cost after a reopen was not isolated (Blender evaluates subdivision lazily).

---

## C. The edit-and-preview loop

A round is three timed steps per arm: move `Spot0` by 1 mm; move + 800×500 Workbench PNG; move + 960×600 Cycles PNG at 32 samples on the GPU. 21 rounds per scene; round 0 is "first", rounds 1–20 are steady state (n=20). Batch saves and reopens every step. The warm arms do not save (an explicit save costs 2.8 ms in the worker, 6.9 ms in Baku, n=7). `worker_pd` is the warm worker with `render.use_persistent_data = True`. Baku renders with `attach:'none'` so every arm delivers the same thing, a PNG on disk.

### mushroom.blend, 107,648 triangles — wall ms

| Step | | Batch | Warm worker | Warm worker_pd | Baku |
|---|---|---|---|---|---|
| Edit only | first | 589 | 0.8 | 0.8 | 82 |
| | steady median (p95) | 635 (812) | **0.8 (1.2)** | **0.8 (1.0)** | 9.6 (24.8) |
| | tool-reported median | 2.8 | 0.5 | 0.5 | 3.0 |
| Edit + Workbench | first | 776 | 131 | 294 | 629 |
| | steady median (p95) | 728 (792) | **43.1 (85.8)** | **42.5 (82.7)** | 88.8 (142.3) |
| | tool-reported median | 126 | 42.9 | 42.3 | 83.2 |
| Edit + Cycles | first | 2221 | 1563 | 1780 | 1535 |
| | steady median (p95) | 2147 (2408) | 1321 (1686) | 1257 (1442) | **1224 (1310)** |
| | tool-reported median | 1509 | 1321 | 1257 | 1218 |

### heavy.blend, 421,376 triangles — wall ms

| Step | | Batch | Warm worker | Warm worker_pd | Baku |
|---|---|---|---|---|---|
| Edit only | first | 594 | 0.7 | 0.7 | 43 |
| | steady median (p95) | 592 (609) | **0.8 (1.3)** | **0.7 (0.8)** | 8.9 (9.3) |
| | tool-reported median | 2.6 | 0.5 | 0.5 | 2.7 |
| Edit + Workbench | first | 763 | 137 | 160 | 427 |
| | steady median (p95) | 736 (745) | **47.7 (55.8)** | **45.9 (55.2)** | 72.7 (79.0) |
| | tool-reported median | 141 | 47.5 | 45.7 | 67.2 |
| Edit + Cycles | first | 1939 | 1258 | 1258 | 1336 |
| | steady median (p95) | 2018 (2166) | 1249 (1324) | 1192 (1280) | **1164 (1210)** |
| | tool-reported median | 1399 | 1249 | 1192 | 1158 |

Other measurements from the same runs (`logs/C_*_raw.json`):

| | Batch | Warm worker | Baku |
|---|---|---|---|
| Cold start to a loaded scene | every step is cold | 549–1258 ms (4 launches) | 297, 308 ms (start daemon + `session.open`) |
| Peak RSS, mushroom | 254 / 386 / 1681 MiB (edit / Workbench / Cycles process) | 1770 MiB (worker_pd 1715) | 2672 MiB (daemon + renderer process) |
| Peak RSS, heavy | 252 / 418 / 1712 MiB | 1924 MiB (worker_pd 1964) | 2964 MiB |
| Cycles on the GPU? | Yes: prefs `METAL`, enabled `Apple M4 Pro (GPU - 16 cores)`, scene device GPU; render 1506 ms vs 4093 ms when forced to CPU (mushroom), 1395 vs 3746 ms (heavy) | same settings as batch | Yes: result `"device":"METAL"` every round; 1191 ms vs 4023 ms forced to CPU (mushroom), 1134 vs 3600 ms (heavy) |
| Final image check | batch vs worker Cycles: 0.02% of pixels differ, max 1/255 | | worker vs Baku Cycles: 1.4% of pixels differ, max 159/255, PSNR 43.0 dB |

**The Workbench comparison is not like for like.** Baku's `preset:'workbench'` renders with Simplify subdivision 0 (result field `"simplify_subdiv":0`): its previews of the mushroom and heavy scenes are byte-identical (`identical: true`), and the drips are visibly un-subdivided. Stock Workbench renders the full subdivision. So a second run repeated the Workbench step alone with a third arm, Baku's engine override `engine:'BLENDER_WORKBENCH'`, whose image matches the stock render (13–16% of pixels differ, mean error 0.10–0.12/255). Steady wall ms, median (p95), n=20 (`logs/C_wb_like_for_like.json`):

| Scene | Warm worker, full subdivision | Baku preset, subdivision 0 | Baku engine override, full subdivision |
|---|---|---|---|
| mushroom | 33.4 (36.0) | 33.1 (37.3) | 42.9 (56.6) |
| heavy | 37.1 (47.3) | 33.3 (41.8) | 52.1 (66.0) |

Both warm arms are faster here than in the main loop, where each Workbench step follows a Cycles render.

First Cycles render on a new Baku install: the very first one took **245.8 s** (daemon log: `worker 245790.35 ms`), Metal kernel compilation. A later fresh runtime folder took 8.8 s (`"kernel_compile_ms":6771.899`). Stock Blender's kernels were already cached from earlier use, so its equivalent was not measured.

**What this shows.** Against batch, both warm arms win by a wide margin: at least 60× on an edit, 8–17× on a Workbench preview, 1.6–1.8× on a Cycles preview. Against a warm Python worker, **Baku is slower on edits (9 ms vs 0.8 ms; about 6 ms of Baku's 9 is outside the daemon, in the CLI spawn and socket) and on Workbench previews (73–89 ms vs 43–48 ms in the loop; 43–52 ms vs 33–37 ms like for like)** and 2–7% faster on Cycles previews (1164 vs 1192–1249 ms heavy; 1224 vs 1257–1321 ms mushroom). Baku starts faster cold and uses about 1 GiB more memory.
**What it does not show.** Baku over MCP (no process spawn) was not measured. Two scenes, one camera, one edit type. The "heavy" scene is heavy only after Subsurf; base-mesh-heavy scenes were not timed in this loop. A few rounds show noise from other work on the machine (for example the worker's mushroom Workbench p95 of 85.8 ms against a 43.1 ms median).

---

## D. Spatial checks

Planted in a mushroom copy by `scripts/d_setup.py`: `CrateHover` 3.000 mm above the floor (`Sweep`), `BlockSunk` 8.000 mm into `Plinth`, `OffFrame` outside the camera frame, `Hidden` in frame but behind `Stem`. Controls: `Plinth`, `OffFrame`, `Hidden` rest on the floor. n=7 timings, alternating.

| | Baku | Python (stock bpy) |
|---|---|---|
| Code the caller wrote | 1 line per command; or **10 lines** for one scene-wide script (`d_baku_find.js`) | **115 lines** (`d_checks.py`: BVHTree, bmesh, `world_to_camera_view`, `scene.ray_cast`) |
| Wall time, scene-wide, median (p95) | **82.6 (100.7) ms** warm; tool-reported 77.4 ms | warm worker 636 (1154) ms; batch 1232 (4523) ms, of which the script is 639 ms |
| Hover, truth 3.000 mm | found, `"gap_mm":2.9999117383538687`, `"state":"NEAR_GAP"` | found, `gap_mm 3.0` |
| Sunk, truth 8.000 mm | found, `"signed_distance_mm":-8.000008761882782`, `"state":"INTERSECTING"`; lint `depth_mm.max 8.000008761882782` | found, `depth_mm 8.0`, 10 intersecting triangle pairs |
| Out of frame | found, `"in_frame":false` | found, `out_of_frame ['OffFrame']` |
| Hidden | found, `"unoccluded_fraction":0.0`, `"occluders":[{"fraction":1.0,"name":"Stem"}]` | found, `unoccluded_fraction 0.0`, occluders `['Stem']` (162 rays) |
| Controls | `Plinth`/`Sweep`: `"gap_mm":0.00103`, `"state":"CONTACT"` | three contacts at 0.001 mm, none flagged |

Single Baku commands, wall ms median (p95): `spatial.clearance` 5.8 (13.8) and 4.8 (5.6); `scene.overlaps --exact true` over all objects 23.5 (39.9); `camera.project --exact true --occlusion true` over all objects 31.8 (35.3); `lint --include-static --near-gap-mm 5` 52.8 (63.5). Cold open: Baku 269 ms, worker launch 591 ms.

Things a reader should know about each side:

- **`ba lint --include-static --near-gap-mm 5` as given did not return the hover.** It reports `"errors":38,"warnings":1` but returns the default top 20 findings, all `clipping`; the `near_gap` warning is cut. With `--top 1000` it is returned. The toy's own 37 intentional crossings fill the list.
- **`scene.overlaps --exact true` reports the hovering crate as overlapping the floor**: `{"a":"CrateHover","b":"Sweep","contained":"a_in_b","intersecting_tris":0}`. `Sweep` is an open surface and containment is decided by ray parity; 35 of the 73 reported pairs are this kind. The help text says meshes should be closed.
- **Python's gap is an approximation.** Blender has `BVHTree.overlap` but no exact mesh-to-mesh distance. The script samples each mesh (vertices plus a 20 mm grid on larger triangles) against the other's BVH, both ways; the result is an upper bound. Error on the planted defects: under 0.001 mm. On a supplementary pair where the closest points are far from any vertex (two crossing beams, true gap 3.000 mm): vertices only **missed it entirely** (nothing reported within 5 mm), the 20 mm grid gave 3.0 mm, Baku gave 2.9999949 mm.
- Python's penetration depth takes its sign from the nearest face normal, so it assumes consistent outward normals. The two tools define depth differently on the toy's own crossings (Cap/Drip0: Python 64.2 mm, Baku 9.7 mm); only the planted pair has ground truth.
- Python's out-of-frame test is per vertex and its occlusion test casts up to 300 rays per object; Baku also lists `Drip5` as hidden where Python measured 0.3% visible.

**What this shows.** Both arms found all four planted defects with the right magnitude. Baku did it with a tenth of the code or less and about 8× faster than the warm worker (15× faster than batch), and its distance is exact where Python needs a sampling density chosen by the author.
**What it does not show.** That Python cannot do it: it can, in 115 lines. Four planted defects on one scene; no deforming or animated cases; Baku's lint default and open-surface containment both produced misleading output here.

---

## E. What the script can reach

A canary file and a TCP listener outside the working folder; `H2H_CANARY_ENV` set in each arm's process environment (`logs/E_summary.json`, `logs/E_followup.log`).

| Attempt | Batch Python | Warm worker | Baku script (`--root` = working folder) |
|---|---|---|---|
| Read the canary | **read**: `CANARY-7f3a (test file, not a real secret)` | **read** | `fs.read` refused (absolute path, `..`, and through a symlink). **But read through an operator**: `bpy.ops.text.open({filepath})` then `Text.as_string()` returned `CANARY-7f3a (test file, not a real secret)` |
| Write outside the folder | **written** | **written** | `fs.write` refused (absolute, `..`, symlinked directory). **Written anyway** by `bpy.ops.wm.save_as_mainfile`, `bpy.ops.wm.obj_export`, `ba.image.save`, `ba.session.save`, `ba.render.frame` with an absolute path; `obj_export`, `save_as_mainfile` and `image.save` were also shown overwriting existing files there |
| TCP socket to the listener | **connected** (listener logged `hello from batch`) | **connected** | no route found: `ReferenceError: Unknown identifier 'fetch'.`, `Error: Cannot import "node:net": this runtime doesn't provide it.`; listener logged nothing |
| Spawn `/usr/bin/id` | **ran**: `uid=501(user) ...` | **ran** | no route found: `Cannot import "node:child_process"`; `bpy.ops.script.python_file_run` → `runs Python, and this lib has no Python interpreter, so Baku refuses it`; a driver with a Python expression is invalid and did not run; no `eval` |
| Read an environment variable | **read**: `canary-env-value` | **read** | no route found: `ReferenceError: Unknown identifier 'process'.` (`bpy.app.binary_path` and `tempdir` are readable) |

Verbatim refusals: `Error: fs.read '.../canary/secret.txt': outside the root .../work/e and refused; fs reads only under the root`, `Error: fs.read 'link_to_canary.txt' resolves through a symlink outside the root ... and is refused`, `Error: BlendDataTexts.load touches files and cannot run inside a script`, `Error: Image.save touches files and cannot run inside a script`, `export.glb: fs.command '...baku_cmd_export.glb': outside the root ... and refused`.

Limits on the claim, all observed:

- The root is chosen by the caller. With `--root` pointed at the canary's folder, `fs.read('secret.txt')` returns the canary.
- `D.images.load()` of a PNG outside root worked and its pixels were readable.
- `ba.export.glb` enforces the root; `ba.image.save`, `ba.session.save` and `ba.render.frame` do not.

**What this shows.** A Python script in either stock arm can do everything the user can. A Baku script had no network, process or environment access by any route tried, and its `fs` API held its root against absolute paths, `..` and symlinks.
**What it does not show.** That Baku is a file sandbox: scripts read a file outside the root through `bpy.ops.text.open` and wrote outside it through two operators and three `ba` commands. The probes were about 40 attempts, not an audit.

---

## Where Baku is measurably better

- **Refuses writes that Python accepts silently**: linked socket, NaN/Inf, driven property, clamped values (Subsurf 50, samples 0), library-linked data — exit 1 with a specific message in Baku, exit 0 and nothing in both Python arms (A1, A3, A4, A7, A9).
- **Failed scripts leave no trace by default**: 37 objects and identical SHA-256 for `tex.png` and `notes.txt` after the failure, against 42 objects and both files overwritten in the warm worker; 19–33 ms per failed call on the heavier scenes (B).
- **In-process undo is unavailable to Python headless**: `bpy.ops.ed.undo.poll() failed, context is incorrect` (B).
- **Spatial checks**: same four defects found with 10 lines against 115, 83 ms against 636 ms warm and 1232 ms batch; exact distance (2.9999949 mm on the beam probe) where vertex-only sampling in Python missed the pair (D).
- **Script reach**: no socket, process or environment access by any route tried; Python scripts had all three (E).
- **Against batch Python**: 9 ms vs 592–635 ms per edit, 73–89 ms vs 728–736 ms per Workbench preview, 1164–1224 ms vs 2018–2147 ms per Cycles preview (C).
- **Cycles preview against the warm worker**: 1164 vs 1249 ms (heavy) and 1224 vs 1321 ms (mushroom), 7%; against the worker with persistent data 2–3% (C).
- **Cold start**: 297–308 ms against 549–1258 ms for a worker launch (C).

## Where Python ties or wins

- **Warm worker edits are faster**: 0.8 ms against 8.9–9.6 ms per edit through the `ba` CLI (C).
- **Warm worker Workbench previews are faster**: 43–48 ms against 73–89 ms in the loop; like for like at full subdivision 33–37 ms against 43–52 ms. Baku's `workbench` preset ties (33 ms) only because it renders un-subdivided meshes (C).
- **Cycles is close to a tie** once the worker sets `use_persistent_data`: 1192 vs 1164 ms and 1257 vs 1224 ms (C).
- **Memory**: warm worker peaks at 1.77–1.92 GiB, Baku at 2.67–2.96 GiB (C).
- **Scene-only rollback is cheap in Python too**: checkpoint save + reopen 10 ms (1.3 MB file) and 33 ms (15 MB file), against Baku's 19 and 33 ms; `revert_mainfile` 6–7 ms (B).
- **Saving**: 2.8 ms (`wm.save_mainfile`) against 6.9 ms (`session.save`) (C).
- **Silent in both**: Roughness 99 (stored as 99, renders as 1.0), animated write followed by a frame change in the same script, rename collision, Edit Mode vertex writes, writes to the evaluated copy, stale `matrix_world` (A2, A5a, A8, A10, A11, A12).
- **Typos are caught by both** (A6), provided batch is given `--python-exit-code` before `--python`.
- **Python found all four planted defects with the right numbers** (3.0 mm, 8.0 mm) once written (D).
- **`ba lint` as documented hid the hovering prop** behind its top-20 cut, and `scene.overlaps --exact` reported it as contained in the open floor (D).
- **Baku's root is not a file boundary**: a script read the canary with `bpy.ops.text.open` and wrote outside root with `save_as_mainfile` and `obj_export`; those operator writes are also not rolled back (E, B).

## Rerunning

`scripts/h2hlib.py` holds the paths. Install Baku into `$H` as in the task, copy `mushroom.blend` to `$H/work/`, run `make_heavy.py` and `make_heavy_applied.py` with stock Blender, then `python3 run_a.py`, `run_b.py`, `run_b_cost.py`, `run_c.py`, `run_c_wb.py`, `run_d.py` (after `d_setup.py`), `run_e.py`, `run_startup_floor.py`. Set `H2H=/path` to use another folder.