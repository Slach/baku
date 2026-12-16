## Viewer HUD, frame truth, compare and farm-state pitfalls

1. **On-screen controls clutter and bury the picture** (apps: Nuke, AE, Fusion)
   - Evidence: Nuke and Fusion open handles for open tools, creating a "clutter of onscreen controls, which could lead to you changing properties in the wrong node" — https://conradolson.com/four-nuke-preferences-i-always-change-immediately
   - Agent-first verdict: KEEP — a review monitor must prioritize unobstructed picture; geometry belongs to the agent, not the director.
   - Rule for Baku: Program monitor boots with zero overlays at 1440x900; guides, lint boxes, notes and safe areas are independent toggles in one drawer, plus Hide All (H).

2. **Hidden viewer mode makes the monitor silently stale** (apps: Fusion, Nuke)
   - Evidence: Fusion's padlock is noticed only after realising the viewer is frozen: "the button's primary use is to inform you that you've accidentally locked your Viewer with the Ctrl+L hotkey" — https://bryanray.name/2017/02/01/blackmagic-fusion-tracking/
   - Agent-first verdict: KEEP — a stale frame during review is a correctness failure, not a minor annoyance.
   - Rule for Baku: Monitor header always shows LIVE or LOCKED @ F####; locked adds a corner watermark and dimmed frame. Every mode key has a clickable chip; scrubbing while locked offers Unlock, never stays frozen.

3. **Timecode units change with zoom and shorthand** (apps: AE)
   - Evidence: AE switches to labels like "01:00f", prompting: "Super confusing. I've spent 2 hours trying to figure out how to read the timeline and change from frames to seconds." — https://community.adobe.com/t5/after-effects-discussions/why-is-f-appended-after-time-unit-instead-of-frame-unit/m-p/13218042
   - Agent-first verdict: ADAPT — keep both time views for context, but never make the unit a zoom-dependent mystery.
   - Rule for Baku: Readout order: shot, take, F#### (0-based, global origin stated), timecode HH:MM:SS:FF, fps; Copy emits all; unit never changes with zoom.

4. **Cache bars use unexplained, shifting colors** (apps: AE, Blender)
   - Evidence: An AE novice found "the progress bar turns from green to blue, and it never finishes"; experienced users report the blue bar vanishing — https://community.adobe.com/questions-529/blue-green-bar-when-previewing-composition-65595
   - Agent-first verdict: DISCARD — RAM-versus-disk authoring internals mean nothing to a director; replace with plain-language state.
   - Rule for Baku: No color-only cache bars. One pill reads Preview: Ready / Rendering / Partial / Not rendered with hover detail; preview state is visually separate from final render.

5. **A/B compare setup is opaque and fails black** (apps: Nuke, Fusion)
   - Evidence: Nuke/Hiero users got "B remains black"; one concluded: "The UI design of the AB viewer is complicated to understand." — https://community.foundry.com/discuss/topic/105614/ab-viewer
   - Agent-first verdict: ADAPT — comparing r26→r27 and p1/p2/p3 is central, but should need no buffer literacy.
   - Rule for Baku: Compare slots name their content (A: r26 · p1, B: r27 · p2); A/B keys flip full-frame; setting B never clears A; empty B shows Choose comparison placeholder, never black; wipe labels both sides.

6. **Wipe divider disappears when zoomed or panned** (apps: Fusion, Nuke)
   - Evidence: Fusion manual admits "you will have either zoomed in or panned so far from the viewer divider that it's no longer visible in the viewer" — https://documents.blackmagicdesign.com/UserManuals/Fusion21_Manual.pdf?_v=1783666810000
   - Agent-first verdict: KEEP — the wipe is the fastest visual diff; losing its handle turns comparison into a reset ritual.
   - Rule for Baku: Double-clicking the wipe handle recenters it at 50%; if panned off-frame, an edge tab and minimap keep it grabbable; W toggles wipe, arrows nudge 1%, Shift+arrows 10%; position persists per pair.

7. **Render UI freezes or reports false completion** (apps: AE)
   - Evidence: An AE render was "stuck on 86% (Frame 17 of 22)" while the output was already finished and playable; Stop did nothing — https://community.adobe.com/t5/after-effects-discussions/ae-2022-render-get-stuck/m-p/13450644
   - Agent-first verdict: ADAPT — replace self-reported progress with externally verified job evidence.
   - Rule for Baku: State: Queued, Running, Stalled, Done, Failed, Cancelled; Done requires verified output frame count. Show last completed frame, heartbeat age; 60s without frame progress = amber Stalled; Cancel acknowledges within 1s.

8. **Farm state hides and stuck jobs lack targeted retry** (apps: Nuke)
   - Evidence: Nuke Frame Server rendering "is stuck on one of the shots (for example 36%)... no error, nothing, just stuck", with no way to trigger that render except reopening the same script — https://community.foundry.com/discuss/topic/160699/frame-server-unreliable-completely
   - Agent-first verdict: KEEP — unattended farm work needs persistent, actionable status, not a hidden log tab.
   - Rule for Baku: Farm tab and header badge always show job count and worst state; each row exposes frame n/N, node, ETA, log tail, Cancel, Retry from failed frame, Add steer note.

### Discarded as legacy NLE clutter
- Node-properties-bin management and per-node handle checkboxes (closing Ramp/Fusion panels, lowering Nuke's maxPanels): the director neither opens tools nor manages a node graph.
- 3D navigation presets, transform handles and per-node Show Controls: authoring affordances the agent owns; Baku only needs read-only scene markers as review overlays.
- Output modules, codec settings, RAM/disk-cache allocation and frame-server worker counts: infrastructure knobs belonging in agent/farm configuration.
- AE's Ctrl-click unit cycling and VSE "Developer Extras" cache-debug displays: debugging controls replaced by invariant dual readouts and labeled states.
