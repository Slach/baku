# Baku UI

Native Blood 0.0.4 director console. Open a `ba edit` directory to watch what
the agent and the farm are doing to a film: follow the current revision and
what changed in it, review picture and sound cues, compare takes, pin retake
notes to an exact frame, and steer an existing `ba` session. Nothing here
trims, moves or keyframes; the director looks and decides, `ba` edits. All
code and dependencies for the console are local to this app.

The look is Anomaly Rune's, ported token for token to `pkg/ui`
(`src/rune_theme.blood`, `src/rune_kit.blood`). Why each control behaves the
way it does is in [`docs/UI-UX-RESEARCH.md`](docs/UI-UX-RESEARCH.md).

## Build

Install the Blood **v0.0.4** toolchain for your host
(`macos-arm64` or `linux-x86_64`), keeping `blood` and `std-store/` together
in `~/.local/blood-0.0.4/`. Set `BLOOD_BIN` to override the executable.
Install Clang with Xcode Command Line Tools on Mac. On Linux use Clang with
C23 support, Wayland, XCB, xkbcommon, FreeType, Fontconfig and HarfBuzz
development headers and libraries, plus wgpu-native 29 and a Vulkan driver.
`WGPU_HOME` defaults to `~/.local/opt/wgpu-29` (include/ and lib/).
The native shell detects headers **at compile time**, including for headless use.

```sh
cd apps/baku-ui
scripts/blood --version
scripts/sync-blood-ui.sh
scripts/tear.sh
scripts/blood build baku.main -o target/baku-ui
target/baku-ui /absolute/path/to/film --session my-session
```

See [PROPERTIES.md](PROPERTIES.md) for the seeded Tear suite, fault proofs,
replay instructions and native smoke check. The suite needs `ba` on PATH.

Sync exports `pkg/ui` from a local Blood checkout at `$BLOOD_REPO` (default
`~/work/blood`). It replaces ignored `pkg/`
and applies `scripts/haunt.diff` there. The small adapter separates native
AX metadata from displayed text without changing the upstream host ABI.
Use `BLOOD_UI_REV` to try another compatible upstream commit.
For the dense-layout tests, optionally symlink a real film directory to
`target/review` before running the tests. Tests read it without invoking `ba`.

## Live Scene on Apple Silicon

Use Python 3.10+ with NumPy and a local engine checkout with its Dawn and SDL3
dependencies already prepared. The sync script never fetches dependencies.
It stages the engine, the app's `viewport/` adapter and the studio shader in
ignored `deps/engine/`. Use an engine with `App.headless_iosurface` and
Blood 0.0.4 support. Re-sync after updating the checkout or adapter. Run
these commands **from `apps/baku-ui`** after syncing the UI:

```sh
BLOOD_GPU_REPO="$HOME/work/blood-gpu" scripts/sync-blood-gpu.sh
scripts/blood load .
scripts/blood build baku.main -o target/baku-ui
target/baku-ui --session my-session
# Or keep the film timeline available in Edit:
target/baku-ui /absolute/path/to/film --scene --session my-session
```

Start or open the named `ba` session first. The viewer uses `--no-start`;
it does not reset, open or save a scene. From a different directory pass
`--stream /absolute/path/to/apps/baku-ui/scripts/scene-stream.py`.
The default UI-only setup uses `scripts/sync-blood-gpu.sh --portable`
when no engine has been staged. That build retains the film monitor and
project inventory on Linux and macOS.

- Drag to orbit, Shift-drag or middle-drag to pan, scroll to dolly. Click
  geometry to select its nearest front face. **F** frames the selection,
  **A** fits the scene and **0** resets the orbit. **C** switches between
  the orbit and the active perspective camera with safe area and thirds.
- **Clay** uses studio illumination, screen-space AO and contact shadows.
  **Shaded + Wire** reads material base colors. Both wire modes mask out
  triangulation diagonals using original polygon loops. **Lint** marks
  offending objects, triangle crossings and individual UV triangles when
  reported. Select a finding or an outliner row to follow it in the view.
- **Cycles Check** requests a four-sample PNG from the session camera.
  **Back to 3D** restores the interactive view. The preview is a still.
- `scripts/scene-stream.py` checks the daemon PID and command counter every
  250 ms when idle. Changes trigger an evaluated mesh read, including corner
  normals, world transforms and material slots. The worker stages binary
  triangles before atomically publishing the manifest. A fingerprint skips
  identical frames. Lint runs afterward; results belong to the corresponding
  geometry digest. **Refresh** requests another sample. The worker log lives
  under `~/.baku/viewport-<pid>-<clock>/log` while connected.
- On Metal, Dawn renders directly into a new IOSurface for each update.
  `take_iosurface()` waits for the producer queue. `bind_external` retains
  the completed surface in slot 2, and the viewer immediately releases its
  own reference, even on bind failure. Replacing the slot lets in-flight
  Metal work finish with the prior texture. Switching sessions or closing
  the window clears the slot. Film plates (1) and Cycles (3) are separate.
- If native sharing is unavailable, the viewer uses an ordinary headless
  renderer with `read_pixels` and `upload_external`. A failed take or bind
  migrates the resident mesh bank and redraws on this path. `--rgba` forces
  the fallback for comparison.
- Add `--orbit-bench` to an interactive session launch for 20 warmup frames
  and 240 timed orbit frames, or `--resize-bench` to change the render
  target size on each frame. Both print the active path, frame interval,
  CPU time through UI submission and time in `flush` (p50/p95), then exit.
  These timers measure submission, not when the display scans out a frame.
  Expect `IOSurface` and `readback_bytes=0` on a sharing-capable device.
- Haunt exposes `baku.viewport.3d`, `baku.viewport.shading.*`, and
  `baku.viewport.{gate,cycles,orbit,frame,all,reset,refresh}`. The Hex
  fragment includes `shading_mode`, `camera_gate`, `camera_pose`, scene
  inventory and bounds, selection and findings. Pose is `[eye.xyz,
  target.xyz, up.xyz, vertical_fov_radians, near, far]` in renderer space
  (Blender `(x,y,z)` maps to `(x,z,-y)`). Use the same `--session NAME`
  in place of the film path when exporting a standalone recording.

## Review

- **Steering bar**: the revision, then what changed since the last revision
  you acknowledged (`since r25  +7 takes · 7 picks`). The comparison is
  between two committed timelines and shot records in `history/`. Pressing it
  opens the list in the Shot tab, where **Mark reviewed** acknowledges the
  open revision; the mark is kept per project in `ui-reviewed-<key>.json`.
  Shots and cues the agent touched carry an accent dot until then. The state
  pill reads `No session`, `Idle`, `Rendering 212/600` or `Stalled 4 m` (a job
  whose farm heartbeat is older than ninety seconds); its dot breathes only
  while something runs.
- **Cancel Job** sits with the job, away from Build, and asks once in place:
  the first press arms it for four seconds as `Confirm cancel job-41?`, a
  second press inside the window runs `ba job.cancel`. Escape, any other
  action or the deadline relaxes it. No key ever cancels a job.
- **Monitor**: the picture on a neutral matte with nothing drawn over it. The
  bar above names the shot, the take on screen, the camera and the lint count.
  **Compare** shows the nearest other take of the shot at the same frame
  (`A p3` / `B p2`, or the backtick key). It is a look, never a pick: the
  context keeps naming the picked take, and it ends when the playhead leaves
  the shot.
- **Transport**: Space plays/pauses picture, arrows step one frame, `[` / `]`
  jump shots. The readout pairs time (`MM:SS.CC`, the same string the context
  carries) with the frame. Playback follows the picture clock; this version
  doesn't play sound. While a note is being typed, these keys type.
- **Timeline**: drag the ruler to scrub, click a shot or a cue to select it.
  `-` / `+` zoom about the playhead, which keeps its place on screen; `0`
  fits the film. A wheel over the timeline slides the view, with Cmd (Ctrl on
  Linux) it zooms a fifth at a time about the frame under the pointer. Zooming out
  stops at the first film edge to keep that anchor; Fit resets both edges. The
  strip along the bottom is the whole film. None of these move the playhead;
  when it is left off screen a **Playhead** button offers the way back.
  Ruler labels step so they can never touch, and cuts reach up into the ruler.
- **Audio lanes** show simultaneous cues in separate rows, each with its
  measured envelope (read from the cue's own PCM WAV; a missing or float
  source draws none), its FX and ducking tags and its gain. `S`, `M` and `–`
  on a lane solo, set aside or fold it. They are looks for the review and
  change nothing in the mix or the published context. The master readout is
  the configured delivery target; an analysed cue shows where it sits on the
  same scale.
- **Shot**: selecting a take runs revision-checked `ba edit apply` with
  `take.pick`. Build runs `ba edit build` at the displayed revision. The
  timeline is reloaded when `project.json` advances. A lint finding selects
  the object at fault.
- **Scene**: the same `ViewportSurface` at full size beside the scene's
  objects, the camera's lens and the lint findings; an object a finding names
  carries its mark. `stage_view` only consumes an image handle and aspect
  ratio. With a connected session and the Metal adapter it displays
  [live 3D](#live-scene-on-apple-silicon); otherwise it displays the plate.
- **Farm**: choose the live session matching the shot. Lint checks that
  session at the local source frame. Cancel Job targets the displayed session
  job via `ba job.cancel`, not an `edit build` subprocess. The UI never opens
  a blend in a running session. `ba` must be on PATH. `--session` or
  `BAKU_SESSION` selects the initial session. `--farm FILE` overrides
  `~/.baku/farm/status.json`. Optional `~/.baku/ui-workers.json` maps full
  worker IDs to short display names.
- **Retakes**: enter a note and pin, or use Flag Retake anywhere. The row
  above the button shows the exact address the note lands on (revision, shot,
  take, frame). Click a pin to jump. A pin whose shot has since moved to
  another take says so (`Take moved on: p2 → p3 since r20`); pins are never
  re-timed or dropped. A same-take pin also warns when its shot changed after
  pinning, even if an undo restored the pick. Pins persist in
  `ui-flags-<project-key>.json` under the UI home. Copy Agent Context copies the current snapshot as JSON.

The reader follows catalog pages, pinned scenes, takes, source ramps, reel
blobs, image assets and numbered PNGs. Unregistered shots can supply
`shots/<shot>/scene.json` with `blend_path`, `camera` (`name`, `lens_mm`),
and `objects` (names or objects with `name`). For example, in an already
open session, this read-only query prints the optional inventory:

```sh
ba --no-start --session my-session script.run --code \
  'const c=C.scene.camera;return {camera:c?{name:c.name,lens_mm:c.data.lens}:null,objects:Array.from(C.scene.objects,o=>o.name)}' |
  jq .result
```

`baku.take/1` directories are read-only. `sources.json`, when present, maps
exported cuts back to their original shot and pick. The monitor displays
decodable plates; EXR-only deliveries retain timeline/context but need PNG
previews. Transitions are not recomposited. Offline media never reuses a
previous shot's pixels.

## Haunt and Hex

The slab tree supplies presented bounds, label, value, and an identity for
every control. macOS exposes `baku.monitor`, `baku.playhead`,
`baku.timeline.clip.<shot>`, `baku.timeline.stem.<id>`,
`baku.inspector.take.<take>`, `baku.farm.worker.<id>` and `baku.action.*`
as AX identifiers. Further uses of one shot append the placement ID.
This revision adds, without renaming any of those: `baku.revision`,
`baku.review.ack`, `baku.compare.A` / `.B`, `baku.transport.*`,
`baku.zoom.*`, `baku.playhead.reveal`, `baku.track.<role>.solo` / `.mute` /
`.fold`, `baku.lint.finding.<n>`, `baku.scene.object.<name>`,
`baku.retake.<n>` and `baku.session.<id>`. `baku.action.cancel` keeps its
identity and value while it is armed. Every button and field in every view
carries a `baku.` identity; the tests refuse a frame where one does not.

Interactive actions atomically replace `~/.baku/ui-context.json` and append
one matching line to `~/.baku/ui-events.jsonl`. `baku.ui.context/1` uses Unix
milliseconds, zero-based frames and half-open cue ranges. `take_pick` records
the requested take alongside the displayed take; the subsequent `revision`
event records the committed pick. Camera, `viewport_mode`, `selected_objects`,
clip/source coordinates, active stems and pinned flags travel with the frame.
The AX monitor also carries the revision, active stem IDs and pinned flags.
The schema is unchanged; `compare`, `reviewed` and `select_finding` are new
values of `event`. These are local inputs for Hex; no `ba` MCP payload
changes are required.

## Reproducible capture

```sh
target/baku-ui /path/to/film --frame 1600 --left 1280 --span 528 \
  --tab audio --stem music.flood --diagnostics meter.json \
  --lint lint.json --since 25 --screenshot target/audio.png
```

Tabs: `shot`, `audio`, `retakes`, `farm`. `--scene` selects Scene.
`--diagnostics` accepts the JSON from `ba edit get --args '{"wav":"…"}'`.
`--flags FILE` imports a JSON array of pins; `--home DIR` isolates UI data
and session discovery. `--since REV` sets the revision the change marks
compare against. `--press ID,ID` presses controls by their `baku.` identity
before the capture, through the same path Haunt uses, to show a state:

```sh
target/baku-ui /path/to/film --frame 1600 --tab farm \
  --press baku.compare.B,baku.track.sfx.solo,baku.action.cancel \
  --screenshot target/states.png
```

`--screenshot` renders 1440×900 offscreen and exits without publishing
events or launching `ba`; `--scale 2` renders the same frame at 2880×1800
with half-point hairlines. `--gallery` shows the kit on one page, for judging
its materials on a new host. `--frames N` bounds the native window loop for
launch testing.

### Hand off a recording

For a Hex recording, use its capture start and end (Unix milliseconds) to
emit a **ScrawlBundle fragment**. This is a local export, not automatic
ingestion by Hex. It doesn't edit an existing recording.

```sh
target/baku-ui /path/to/film --hex-start-ms "$START" --hex-end-ms "$END" \
  --hex-out target/context-fragment.json
```

The fragment contains the last pre-recording `context` and per-key
`contextChanges` (`{t,key,value}`, `t` in milliseconds from capture start).
Merge them with the recording's existing context and time-sort the combined
changes. The projection keeps short `baku.*` fields separately for the agent
summary and includes lossless JSON strings in `baku.active_stems_json` and
`baku.retake_flags`. Refer to the original event at `START + t` for full provenance.
Playback updates the live snapshot on displayed frames and logs play, cut
and pause boundaries; only interactive seeks log individual scrub events.
