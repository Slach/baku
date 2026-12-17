<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/baku-dark.svg">
    <img alt="Baku" src="assets/logo/baku-light.svg" width="440">
  </picture>
</p>

<p align="center"><b>Blender for coding agents.</b></p>

Baku is Blender 5.3 running headless as a warm process that an agent drives from the `ba` CLI or over MCP. The agent writes [Psychoscript](https://github.com/anomalyco/psychoscript): JavaScript with the names of Blender's Python API, so `bpy.data.objects` is `D.objects`.

Blender's Python API was made for a person at a viewport. It accepts writes that have no effect and says nothing, it cannot undo without a window, and checking a scene means writing the check yourself. Baku changes those three things. [Measured against Python](#measured-against-python) shows by how much, and where Python is still the better tool.

<p align="center">
  <img alt="Yellow goo pours onto a glossy one-eyed mushroom toy, spreads over the cap around the eye and drips off the rim" src="assets/readme/pour.webp" width="820">
</p>
<p align="center"><sub><a href="examples/mushroom.js">examples/mushroom.js</a> builds the toy and <a href="examples/goo.js">examples/goo.js</a> pours the goo: 469,564 particles, 120 frames solved in 134 s on an M4 Pro's GPU, rendered in Cycles at 4.7 s a frame.</sub></p>

[Install](#install) · [Set up your agent](#set-up-your-agent) · Linux x86_64, macOS Apple silicon, Windows x64

## Measured against Python

Stock Blender 5.3.0 on the same M4 Pro, driven two ways: a batch script (`blender -b file.blend --python script.py`) and a warm headless worker that runs Python sent to it over a socket, which is how Blender MCP add-ons work. The scripts and the full results are in [benchmarks/vs-python](benchmarks/vs-python/).

### A write that does nothing is an error

| The script | Python, batch or warm | Baku |
|---|---|---|
| sets a colour on a shader socket that is linked | exit 0, no message; the link still wins | error, script rolled back |
| sets `location.x` to NaN | exit 0; the object's matrix becomes NaN | error, script rolled back |
| writes a property that a driver controls | exit 0; the value reverts at the next update | error, script rolled back |
| sets Subsurf `levels` to 50 | exit 0; stored as 11 | error, script rolled back |
| writes to an object linked from a library | exit 0; changed in memory only | error, script rolled back |

What Baku returns for the first row:

```text
Error: NodeSocketColor.default_value: socket 'Base Color' of node 'Principled BSDF' in node tree
'Shader Nodetree' is linked from 'Tint'.Color; disconnect the link to set the default value
```

Neither says anything about a rename that collides and becomes `Target.001`, vertex writes in Edit Mode, writes to an evaluated copy, or Roughness set to 99. Both catch a misspelt property.

### A failed script leaves nothing behind

The same script in each: add five objects, recolour a material, overwrite `tex.png` and `notes.txt`, then throw.

| After the failure | Batch | Warm worker | Baku |
|---|---|---|---|
| Live scene | none, the process exited | 42 objects, material changed | 37 objects, as before |
| `tex.png` and `notes.txt` | overwritten | overwritten | restored, same SHA-256 |

A warm worker cannot fall back on Blender's undo. In background mode `bpy.ops.ed.undo()` raises `Operator bpy.ops.ed.undo.poll() failed, context is incorrect`. Saving a checkpoint `.blend` before every script and reopening it on failure brings the scene back and leaves the files overwritten. Baku's failed call took 19 ms on a 421,376-triangle scene, rollback included.

Baku does not roll back a `.blend` the script saved, a frame it rendered, or a file written by one of Blender's own export operators. Those stay on disk.

### Checks are commands

Four defects planted in a scene: one object hovering 3 mm above the floor, one sunk 8 mm into another, one out of frame, one hidden behind another. Both tools found all four at the right size.

| | Python | Baku |
|---|---|---|
| Code the caller wrote | 115 lines | 10 lines |
| Time, warm | 636 ms | 83 ms |
| Distance between two meshes | sampled, at a density the author picks | exact |

```js
await ba.spatial.clearance({a: 'CrateHover', b: 'Sweep'});   // gap_mm 2.99991, state NEAR_GAP
await ba.spatial.clearance({a: 'BlockSunk', b: 'Plinth'});   // signed_distance_mm -8.00001, INTERSECTING
```

`ba lint` returns its top 20 findings by default. On this scene the toy's own intended crossings filled that list, and the hover only showed with `--top 1000`.

### Speed

Median of 20 rounds on the 421,376-triangle scene, timed from the caller:

| Per round | Batch | Warm worker | Baku |
|---|---|---|---|
| Edit | 592 ms | 0.8 ms | 8.9 ms |
| Edit and solid preview | 736 ms | 48 ms | 73 ms |
| Edit and Cycles preview, 960×600, 32 samples, GPU | 2018 ms | 1249 ms | 1164 ms |

Baku is much faster than starting Blender for each script. It is not faster than a warm Python worker: edits and solid previews are slower, Cycles is level, and it holds about 1 GiB more memory. Of the 8.9 ms, about 6 ms is the `ba` process starting; MCP was not measured.

### What a script can reach

The Python script, in both arms, read a file outside its folder, wrote one, opened a TCP connection, ran `/usr/bin/id` and read an environment variable. The Baku script found no route to the network, a process or the environment, and `fs` refused absolute paths, `..` and symlinks out of its root. Baku is not a file sandbox, though: Blender's file operators, `session.save`, `render.frame` and `image.save` take any path.

## When Python is the better tool

- You need `numpy`, `bmesh`, an add-on or `.py` tools you already have. Baku has no Python interpreter.
- The job is one conversion or one render. `blender -b` starts in half a second, and a crash before the save leaves the file untouched.
- You want the fastest edit loop and a failed script costs you nothing. A warm worker wins the table above.
- A person wants to watch and steer in the viewport.

We have not measured whether models make more mistakes writing Psychoscript than Python.

## A round

A round is one script. This one opens a file, makes an edit and asks for a preview:

```sh
ba --session shot script - --root /work <<'EOF'
await ba.session.open({path: '/work/shot.blend'});   // first round only
const hero = D.objects.get('Hero');
hero.location = [1, 0, 0];
hero.modifiers.new('Bevel', 'BEVEL').width = 0.02;
return await ba.render.frame({path: '/work/r1.png', preset: 'workbench'});
EOF
```

The reply is JSON: the script's return value, the files it wrote, previews to open and any warnings. A failure names the line and the fix, and says the scene was rolled back (abridged):

```text
{"ok": false, "error": {
  "code": "INVALID_STATE",
  "message": "<program>:5:14: Error: render.frame: No active camera in scene",
  "fix_hint": "The scene has no active camera. Open a .blend with a scene camera or configure
               one first (camera.fit), then render again. The scene was rolled back to before
               the run.",
  "details": {"rolled_back": true, "line": 5, "column": 14}}}
```

<p align="center">
  <img alt="The same mushroom as a wireframe preview, a solid preview and the final render" src="assets/readme/previews.jpg" width="820">
</p>
<p align="center"><sub>Three presets of <code>render.frame</code>: wireframe, solid and the scene's own Cycles settings. The toy took 1.7 s to build with a draft render, and 11 s for the final 1600×1000 frame at 200 samples.</sub></p>

<p align="center">
  <img alt="A contact sheet of four angles on the mushroom: hero, eye close-up, three-quarter and ground contact" src="assets/readme/sheet.jpg" width="820">
</p>
<p align="center"><sub><code>render.contact_sheet</code> as Baku wrote it: four camera positions that are not in the scene, one call, 5.7 s.</sub></p>

## Also built in

- A GPU solver for liquids, smoke and fire (`ba fluid`). Cloth and rigid bodies bake through `bake.physics`.
- `ba lint` for clipping, buried objects and UV problems across a frame range, with baselines so only new findings show.
- `render.frame` with a `reference` image reports how far the framing, exposure and colour are from it.
- Sculpt strokes that replay, textures cut and de-lit from photos, normal and AO maps baked on the GPU, and export to glTF, USD, Alembic, FBX, OBJ and STL.
- `ba edit` cuts PNG shots and WAV stems into an MP4 with revision history and a BS.1770-4 loudness target, then verifies the file.
- `ba worker` pairs machines so idle ones render Cycles frames and contact-sheet tiles.
- One named session per agent. Editing runs on the CPU and never waits for a render, GPU renders queue for slots, and `ba task` hands work from one agent to another.

## Install

```sh
curl -fsSL https://anoma.ly/release/baku/cli/stable/install | sh
```

Windows x64 (PowerShell):

```powershell
irm https://anoma.ly/release/baku/cli/stable/install-ps1 | iex
```

In a sandbox where `~/.baku` isn't writable, run `ba` with `BAKU_RUNTIME_DIR=/tmp/baku`.
## Set up your agent

Paste this to your agent:

```text
Set up Baku, a headless Blender for agents
(https://github.com/anomalyco/baku):
1. Install it:
   Linux/macOS: curl -fsSL https://anoma.ly/release/baku/cli/stable/install | sh
   Windows (PowerShell): irm https://anoma.ly/release/baku/cli/stable/install-ps1 | iex
2. Add the skill: copy ~/.local/share/baku/current/skills/baku (Windows:
   %LOCALAPPDATA%\baku\current\skills\baku) into your
   skills folder. Check that "baku" is listed. If it's missing, refresh
   the skill list or ask the user to do so.
3. Connect it: use the ba CLI, or add the MCP server "baku" with
   the command: ba mcp --session film7-shot04
   Replace film7-shot04 with a unique name. Without --session or
   BAKU_SESSION, legacy clients share "default".
   For OpenCode, use this global mcp.servers.baku entry to share one
   process across folders, with independent Blender sessions:
   {"type":"local","command":["ba","mcp"],"cwd":"~","pool":true}
   Stateless MCP has no default session: create one with
   session_open({session:"film7-shot04",path}) or session_reset({}).
   A supplied name creates or replaces its scene. Omit it for a new id.
   An anonymous foreground reset expires after 10 minutes unused.
   Pass the id to Blender tools. Reconnect with session_list({}), never
   by reopening. Use absolute paths. Set a unique request_key on the
   original open/reset and reuse it on retries within 24 hours.
   For direct tools, --no-output-schema reduces catalog size; keep
   output schemas for code mode. schema_search and schema_describe
   take an optional session
   (any live one answers). ba session.list is the same local view from
   the CLI, for this runtime root. Save before a session ends, and
   close only your own with session_shutdown({session}).
4. Check it: ba --session setup session.ping,
   then ba --session setup session.shutdown
5. Learn it from the tool: ba guide, ba --help, ba describe <command>. Over MCP, use `ba_describe {topic}` for one guide section, e.g. `{"topic":"bpy to JS"}`.
```

## Learn more

- `ba guide` is the reference an agent reads: the loop, `bpy` in JavaScript, physics, errors and jobs. `ba describe <command>` gives one command's parameters and an example.
- [Operating Baku](OPERATING.md): how editing and GPU rendering are kept apart, reviewing an edit in one call, shader caches, render workers and idle checkpoints.
- [Session RPC](SESSION-WATCH.md): list sessions, stream a scene's evaluated changes and ask for previews, locally or from a paired machine.
- [Render workers](crates/ba-farm/README.md): pair machines and share idle render capacity.
- [GPU liquids](crates/ba-fluid-gpu/README.md), [cloth](crates/ba-cloth-gpu/README.md) and [rigid bodies](crates/ba-rigid-gpu/README.md).
- [Baku Edit](DESIGN-AND-BENCH.md): the film editor behind `ba edit`.
- [Extensions](extensions/README.md): searchable packs of operations that add nothing to the MCP tool list.
- [Baku against Python](benchmarks/vs-python/): the five experiments behind the tables above, with scripts.
- [Changelog](changelog/) and [benchmarks](benchmarks/tasks/README.md). The property and model-based tests are in [tear/](tear/).

Baku links Blender and is licensed under the [GPL v3](LICENSE). Blender is a registered trademark of the Blender Foundation; Baku is an independent project.