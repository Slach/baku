# Operating Baku

How sessions, GPU renderers, caches and render workers behave. An agent learns the commands from `ba guide`; this page is for whoever runs the machine. Start with the [README](README.md).

## Editing and rendering

Each document has its own CPU-only Blender process. Opening, scripting,
saving and restoring scenes never reserve GPU capacity. You can keep editing
other documents while the card is busy. A job still owns its own session
until it finishes. Use `job.wait` or `job.cancel` with that session.

EEVEE, Workbench, GPU Cycles and GPU image bakes use isolated render workers.
The first GPU call starts one; the next can reuse its loaded scene, shaders
and persistent render data. `render.frame`, `render.sequence` and
`render.contact_sheet` use the same parameters as before. A Cycles CPU
render runs in the editor. `device: "CPU"` always bypasses GPU admission.
`bake.physics` and `bake.clear` modify the live scene and stay local.

`session.info.pid` identifies the editor. `gpu.enabled` reports whether
GPU rendering is allowed, not ownership of a GPU context. `gpu.worker_pid`
is null until a renderer is running. `gpu.vram_mib` is the renderer's
latest measured usage where the driver supports it. `session.ping` with
`init_gpu: true` explicitly warms the renderer. A failed renderer leaves
the editor and its undo history alive. Retry a failed render explicitly.

Two host policies are independent: `gpu_slots` (default 2 concurrent GPU
renders) and `max_gpu_sessions` (default 3 warm GPU processes). When a new
renderer needs capacity, the least recently used idle replica exits. The
author keeps the scene, snapshots, job history and preview files. Only
GPU work waits for a renderer. Under VRAM pressure an idle renderer can
also release render data without unloading its scene. A renderer is idle
between GPU calls even if its author is still computing inside a script.

`config.set` never starts a renderer. AUTO and CPU work without one.
To apply or persist a named GPU backend, warm the renderer first with
`session.ping` and `init_gpu: true`. `apply_engine: false` can store an
unverified backend only as a session preference.

Worker heartbeats cover slot waits and long frames, not just changes in
progress. They signal a live connection, not a healthy Blender render.
A stuck background render can keep its slot until you use `job.cancel`.
`render.frame` has no runtime limit. `script.run` enforces its own work
budget, excluding GPU admission waits.

Live simulation caches cannot travel with an isolated render. GPU work
is refused for unbaked cloth, soft bodies, particles, dynamic paint and
rigid bodies, and for simulation zones whose bake cannot be verified.
Use a portable bake where supported, or Cycles CPU in the author.

`gpu.cycles_device` can be `AUTO` until the first GPU request.
`elapsed_ms` includes worker startup, residency admission and scene transfer.
`gpu_wait_ms` covers the GPU slot and VRAM wait. `first_render_in_session`
is per engine and rendering process. The daemon log identifies exact vs
patched scene transfers and their timings.

Inside scripts use `await ba.render.frame(...)` or `await ba.render.sequence(...)`.
Raw `render.render` and `render.opengl` are refused in GPU-enabled sessions.
Isolated bakes return internal image pixels. Vertex colours, external
destinations and dirty tiled images cannot be transferred and are refused.
The renderer checks size and modification time for external inputs,
including image sequences, movie files, UDIM tiles, volumes and disk
caches. Reload or reopen files that change on disk. Inputs that cannot
be verified prevent rendering, not editing. Mesh Edit Mode is flushed
without leaving it. Exit sculpt or paint mode before rendering.

### Review an edit in one call

With a file open, put the edit in `script_run` and its outputs in `post`:

```json
{
  "root": "//",
  "code": "D.objects.get('Hero').location=[1,0,0]",
  "post": {
    "save": "//take01.blend",
    "preview": {"reference": "//target.png"},
    "log": {"path": "takes.jsonl", "entry": {"round": 1, "rationale": "shift right"}}
  }
}
```

`//` means beside the open file. After commit, this writes a fresh copy,
renders `take01.png`, and appends the absolute paths to the optional log.
Use a new name each round on a filesystem with hard links. Parent folders
can be symlinks; outputs must be new and the log must stay under `root`.
On `post.error` earlier steps stand; retry only the missing work. These
copies, rendered images and append-only log entries are published after
commit, outside the file journal. Restoring a snapshot leaves them intact.

Inspect the new view and `post.preview.reference.guide`. The saved frame
stays full size. Set `preview.attach` to `full` for the comparison image,
or use `attach: "none"` on intermediate `ba.render.frame` calls. The
reference must be a different file from the output. Use literal frame
numbers instead of `#` in JPEG and EXR still paths. Trial paths stay in
`previews`; a warning lists up to five skipped paths and counts any others.
`detail: true` requests all views within the reply limit. The next posted
review replaces the previous scratch preview, not its saved image.

### Reusing compiled shaders

Sessions share `<runtime>/shader-cache`. If each task gets a new runtime,
set `BAKU_CACHE_DIR` (or `cache_dir` in the host config) **before startup**
to the same private, writable local directory. Mount just that directory
read/write in each trusted sandbox; keep session directories separate.
For example, with a read-only root in bubblewrap:

```sh
cache="$PWD/.cache/baku-shaders"
mkdir -p -m 700 "$cache"
# Add to the sandbox arguments, after any mounts that hide the parent:
# --tmpfs /tmp --bind "$cache" /tmp/shaders --setenv BAKU_CACHE_DIR /tmp/shaders
```

This root overrides inherited `XDG_CACHE_HOME`, `OPTIX_CACHE_PATH`,
`CUDA_CACHE_PATH`, `__GL_SHADER_DISK_CACHE_PATH` and `MESA_SHADER_CACHE_DIR`
inside Baku. Keep driver databases on local storage. Use separate roots
for different Blender builds to avoid evicting each other's kernels.
Cycles also uses the root for eligible Metal archives on macOS 15.4+. Native Windows Blender
caches under `%LOCALAPPDATA%` follow platform policy.

`BAKU_SHADER_CACHE_SIZE` budgets half for the graphics driver, one eighth
each for OptiX and CUDA, and the rest for Blender SPIR-V. Baku trims only
its SPIR-V share. Drivers manage their own databases; explicit kernel
limits and independent archives can change total usage. Zero disables
persistent caching. If a bucket or trim lock fails, `session.info` reports
`gpu.cache_fallback` with the reason and scratch root. Renderer restarts
can reuse that cache until the session closes. If even the scratch
cache is unavailable, editing continues with disk caching disabled.

### Sharing idle render capacity

Standard builds include [render workers](crates/ba-farm/README.md). To opt
in, run `ba worker join` on the render machine, then
`ba --session film worker host <worker-id>` at home. Paste the short-lived
ticket into the worker's hidden prompt. A grant shares the **whole scene**
with that machine. `ba status` shows available lanes, and
`ba worker revoke <worker-id>` removes access.

Workers with verified containment pull independent Cycles sequence frames
and missing contact-sheet tiles. For OptiX and Metal together, enable
`mixed` previews on both machines. Home compares a shared frame before
assigning work to a different GPU profile and keeps the job and final files.
See the [Linux–Mac validation](CROSS-OS-VALIDATION.md). Unconfigured
installations start no farm services.

### Idle checkpoints

At idle timeout a GPU-enabled session parks an eligible scene and exits.
`ba-daemon --park-on-idle` opts a CPU-only session into this behavior.
Other idle sessions shut down. `idle_shutdown_secs: 0` disables the timer.
Save first: unparkable unsaved changes will be lost.

`ba session.list` shows parked documents and quarantined manifests. Listing,
closing and reading completed jobs do not wake a scene. Continue by id; an
explicit open/reset replaces the scene. A CPU-only wake of a GPU-enabled
document reports `_recovery.warning`. A CPU-only document stays GPU-free.

Checkpoints live in `<runtime>/sessions/logical/<id>/`. Waking releases
the space. At the next park, expired checkpoints including unsaved edits
are collected first (`parked_ttl_secs`, default 86400; 0 disables expiry).
The `max_parked_bytes` limit (default 4294967296) evicts replaceable copies
oldest first and protects unexpired unsaved changes. An expired name reports
the eviction reason; explicitly open/reset it to start over.
