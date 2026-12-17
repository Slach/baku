<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/baku-dark.svg">
    <img alt="Baku" src="assets/logo/baku-light.svg" width="440">
  </picture>
</p>

<p align="center"><b>Blender for coding agents.</b></p>

Baku runs Blender 5.3 headless and keeps it warm, so an agent can build a scene, render it, look at the picture and fix what is wrong, the way a person does at the viewport. The agent drives it from the `ba` CLI or over MCP and writes its edits in [Psychoscript](https://github.com/anomalyco/psychoscript): JavaScript with the names of Blender's Python API, so what a model already knows about `bpy` carries over. There is no Blender window to keep open, no add-on to install and no Python.

<p align="center">
  <img alt="Yellow goo pours onto a glossy one-eyed mushroom toy, spreads over the cap around the eye and drips off the rim" src="assets/readme/pour.webp" width="820">
</p>
<p align="center"><sub>Modelled, lit, simulated and rendered through Baku from two scripts: <a href="examples/mushroom.js">examples/mushroom.js</a> builds the toy, <a href="examples/goo.js">examples/goo.js</a> pours the goo.</sub></p>

```sh
curl -fsSL https://anoma.ly/release/baku/cli/stable/install | sh
```

Runs on Linux x86_64, macOS Apple silicon and Windows x64. Then [set up your agent](#set-up-your-agent).

## What an agent can do

| | |
|---|---|
| **Build and edit scenes** | Blender's data API in JavaScript: meshes, materials, node trees, modifiers, rigs, animation, the compositor. `D` is `bpy.data`, `C` is `bpy.context`. |
| **Look at its own work** | A preview in milliseconds, a labelled contact sheet of several angles in one call, and a comparison against a reference image that says how far off the framing, exposure and colour are. |
| **Catch mistakes before the render** | `ba lint` ranks clipping, buried objects and UV problems on the evaluated meshes. Exact gaps in millimetres, cross-sections, and what the camera sees, without rendering. |
| **Undo anything** | A script that throws leaves the scene and the files it wrote as they were. Named snapshots restore and diff a scene. |
| **Simulate** | Liquids, smoke and fire on Baku's own GPU solver, with recipes from water and honey to blood. Cloth and rigid bodies baked in one call. |
| **Make assets** | Replayable sculpt strokes, textures cut and de-lit from photos, GPU-baked normal and AO maps, and export to glTF, USD, Alembic, FBX, OBJ and STL with budgets checked first. |
| **Render** | Cycles, EEVEE and Workbench. Editing never waits for the GPU, and other machines you pair can render frames for you. |
| **Finish the film** | `ba edit` cuts shots, mixes and masters the sound to a loudness target and verifies the MP4, with undo, without ffmpeg. |
| **Work in a team** | Every agent gets its own named session. A task board hands assets from one agent to the next, with review. |

## How a round goes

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

The reply is JSON with what changed and where the image is. The agent opens the image, decides what to do next and sends the next script. Blender is already loaded, so the next round starts at once.

When a script fails, the reply says where, how to fix it, and that nothing changed (abridged):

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

The toy at the top of this page took these rounds on an M4 Pro:

1. **Build.** One script made 37 objects, materials, lights and a camera, and rendered a draft, in 1.7 s.
2. **Check.** `render.contact_sheet` rendered four angles in 5.7 s. A solid preview takes under 0.1 s, and a small edit returns in about 10 ms.
3. **Fix.** The close-up showed the highlight floating off the pupil, which the hero angle hid. Two numbers changed and the sheet came back clean.
4. **Render.** The final 1600×1000 frame at 200 samples took 11 s.
5. **Pour.** A second script turned the toy's meshes into colliders and poured goo over it on the GPU fluid solver: 120 frames at 12.5 mm voxels solved in 134 s, then rendered in Cycles at 4.7 s a frame.

<p align="center">
  <img alt="A contact sheet of four angles on the mushroom: hero, eye close-up, three-quarter and ground contact" src="assets/readme/sheet.jpg" width="820">
</p>
<p align="center"><sub>The contact sheet from round 2, as Baku wrote it.</sub></p>
<p align="center">
  <img alt="The eye close-up before and after the fix: the highlight floats above the pupil, then sits on it" src="assets/readme/fix.jpg" width="560">
</p>
<p align="center"><sub>The eye close-up before and after round 3.</sub></p>

## Why not Blender with Python?

| | `blender -b --python`, or an add-on in an open Blender | Baku |
|---|---|---|
| **Start-up** | Blender starts for every script, or a window has to stay open | One warm process per scene; a preview comes back in milliseconds |
| **What the model's code can reach** | Everything Python can: your files, the network, other programs | The scene and Baku's commands. No network, no shell, no Python; `fs` writes only under the folder you name |
| **A script fails halfway** | The scene is left half-edited | Scene edits and file writes are rolled back |
| **Seeing the result** | You write the render, the file handling and the image return | Previews, contact sheets and reference comparison are commands |
| **Checking the result** | By eye | Lint, clearance, sections and camera coverage return numbers |
| **Several agents** | One Blender, one scene | A session per agent, with GPU renders queued between them |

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
- [Changelog](changelog/) and [benchmarks](benchmarks/tasks/README.md). The property and model-based tests are in [tear/](tear/).

Baku links Blender and is licensed under the [GPL v3](LICENSE). Blender is a registered trademark of the Blender Foundation; Baku is an independent project.