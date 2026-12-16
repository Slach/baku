## Blender VSE and Outliner usability for an agent-first director console

1. **Visibility icons contradict each other and the render** (apps: Blender Outliner)
   - Evidence: A user hides an object with the Outliner eye, renders, and objects "still show up"; the thread calls the button "redundant and confusing." — https://devtalk.blender.org/t/hide-object-in-outliner-papercut/16612
   - Agent-first verdict: ADAPT — preview-only isolation and farm-render inclusion are both useful, but must never look like the same eye.
   - Rule for Baku: Outliner rows expose separate labelled controls: "Preview" eye (local only) and "Render in farm" badge; toggling Preview never changes Render, verified by test after each toggle.

2. **Strip labels bury waveforms under file paths** (apps: Blender VSE)
   - Evidence: Labels showing name, path and frame length overlap waveforms used for syncing and are "just visual noise." — https://blenderartists.org/t/vse-sequencer-hide-change-strip-labels-show-video-thumbnails/626202
   - Agent-first verdict: ADAPT — replace source metadata with shot/revision identity and keep the waveform readable.
   - Rule for Baku: Shot strip label is "S04 · p2 · r27"; file paths never render on strips; labels sit in a dedicated 18px top band, collapsing to shot ID below 96px width.

3. **Narrow channel headers cause mute and lock misclicks** (apps: Blender VSE)
   - Evidence: "When channels are super narrow, it's surprisingly easy to mute the wrong channel." — https://blender.community/c/rightclickselect/1Vxo/
   - Agent-first verdict: ADAPT — audio lanes still need mute/solo/lock, but each target must be large, labelled and bound to its lane.
   - Rule for Baku: Stem headers are fixed 132px wide; hovering anywhere highlights the whole lane; Mute/Solo are 28px text-labelled buttons, and muted lanes carry a 3px amber edge plus a "MUTED" tag.

4. **Audio lanes lack built-in per-channel metering** (apps: Blender VSE)
   - Evidence: Blender Studio found complex multi-channel edits "quite limiting"; "channel-wide automations and metering tools" are missing. — https://code.blender.org/2022/06/vse-workshop-may-2022-report/
   - Agent-first verdict: KEEP — a director judging an agent's mix needs per-stem evidence, not automation curves.
   - Rule for Baku: Each stem lane's header shows a live LUFS/peak meter that keeps updating while muted; the master loudness meter stays pinned at timeline right with a −23 LUFS target marker.

5. **Outliner and viewport keep two competing selections** (apps: Blender Outliner + Viewport)
   - Evidence: "The Outliner has its own selection state that is inconsistent with the View-port selection," producing blue-vs-orange indicators and mismatched operations. — https://forum.blender.org/t/confusing-selection-states-in-outliner-and-viewport/12103
   - Agent-first verdict: ADAPT — selection should be a single focus shared by monitor, scene viewport and outliner.
   - Rule for Baku: Exactly one object has the active highlight; clicking a viewport object selects it and scrolls its Outliner row into view, and clicking a row frames it; no Outliner-only selection exists.

6. **Objects buried in deep trees are hard to locate** (apps: Blender Outliner)
   - Evidence: Finding objects "buried deep" in collections "can take several minutes"; the reveal command was known mainly as the "." hotkey. — https://blender.community/c/rightclickselect/g26G/
   - Agent-first verdict: KEEP — deep .blend hierarchies make object-level retake notes impossible to pin without instant reveal.
   - Rule for Baku: Outliner has a permanently visible search field; typing auto-expands ancestors and selects the match; viewport selection auto-reveals the row with a collection breadcrumb.

7. **Large outliners lag and clicks land on wrong rows** (apps: Blender Outliner)
   - Evidence: "I septuple-click on an item, an item 2 positions below gets edited" when a project grows large. — https://blenderartists.org/t/how-to-cope-with-outliner-lag/1460566
   - Agent-first verdict: KEEP — agent-generated scenes are large and may stream updates while the director inspects.
   - Rule for Baku: Outliner list is virtualized; row selection latches on mousedown and renders within 100ms in a 30,000-object test scene; agent updates batch at most 4 times/sec.

8. **Camera lens and lock controls are buried** (apps: Blender Viewport + Properties)
   - Evidence: A film professional "spent 3 days trying to figure out how to frame the camera"; Lock Camera to View hides in a side menu. — https://forum.blender.org/t/lock-camera-to-view-it-was-torture-to-find-it/5473
   - Agent-first verdict: ADAPT — the director should read lens and camera state directly from the program monitor.
   - Rule for Baku: Program monitor always shows a HUD chip "CAM · 35mm · 16:9" (camera name, focal length, aspect); clicking opens a lens popover, and camera-lock is a visible toggle inside that chip.

9. **Muted and selected states wash out label contrast** (apps: Blender VSE)
   - Evidence: Black inactive labels made "hardcoded colors of missing media/data-blocks" "hard to read," prompting a fix. — https://projects.blender.org/blender/blender/pulls/123494
   - Agent-first verdict: ADAPT — take states must stay legible because directors scan many strips quickly.
   - Rule for Baku: Every strip state (default, selected, muted, missing media, agent-rendering) passes 4.5:1 text contrast and pairs color with an icon or text tag; a contrast check runs in visual QA.

### Discarded as legacy NLE clutter
- Retiming, speed effects and preview transforms (VSE roadmap): timing and motion authoring the agent handles, not take review. — https://code.blender.org/2022/06/vse-workshop-may-2022-report/
- Drag-dropping modifiers and constraints in the Outliner: scene-authoring operations with no place in a review surface. — https://forum.blender.org/t/outliner-gsoc-follow-up-feedback/15948
- Node-based coloring and masking workspace: grading authoring, not steering or annotating. — https://code.blender.org/2022/06/vse-workshop-may-2022-report/
- Game-pipeline duplicate naming policy: asset-export taxonomy, irrelevant to film shot review. — https://blender.community/c/rightclickselect/2O0j/
