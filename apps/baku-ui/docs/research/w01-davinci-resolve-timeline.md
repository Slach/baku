## DaVinci Resolve timeline navigation & zoom complaints

1. **Zooming snaps view back to playhead** (apps: DaVinci Resolve Edit)
   - Evidence: "scrolling ahead on the timeline, then decide to change the zoom... the timeline jerks back to where the playhead was." — https://forum.blackmagicdesign.com/viewtopic.php?f=21&t=48631
   - Agent-first verdict: KEEP — Directors lose the region they were inspecting when zooming.
   - Rule for Baku: Zoom anchors on the pointer; if the playhead is off-screen it stays off-screen, and the timeline's visible center shifts by 0 px on zoom.

2. **Zoom-anchor setting is partial and misleading** (apps: Edit 17+)
   - Evidence: "the option to zoom timeline at the cursor... does not work!... Resolve will still zoom at the playhead, not the cursor!" — https://forum.blackmagicdesign.com/viewtopic.php?f=21&t=126283
   - Agent-first verdict: ADAPT — One visible "Zoom around: Mouse | Playhead" control, with no hidden scope.
   - Rule for Baku: The selected anchor applies identically to wheel, pinch, slider, +/− keys, and "fit shot"; active anchor is shown on the ruler.

3. **Wheel zoom steps jump wildly across scales** (apps: Edit, Fairlight)
   - Evidence: "mouse wheel control (opt/alt+scroll wheel) is very jumpy. It jumps from displaying about 1.5 hours to about 6 hours" — https://forum.blackmagicdesign.com/viewtopic.php?f=33&t=184996
   - Agent-first verdict: KEEP — Uncontrolled jumps destroy spatial memory during review.
   - Rule for Baku: Each wheel notch changes zoom by at most 1.25×; zoom snaps to labeled steps (10s/30s/1m/5m/15m) shown beside the ruler.

4. **Scroll and zoom share accidental gestures** (apps: Scenery, Resolve Edit/Fairlight)
   - Evidence: "if you happened to bump your trackpad or scroll while inside of the timeline, you would lose your place and completely change the vertical and horizontal zoom" — https://emilyannstone.com/project/timeline
   - Agent-first verdict: KEEP — Reviewers must never lose their spot from a stray gesture.
   - Rule for Baku: Plain wheel/trackpad scrolls horizontally only; zoom requires Ctrl/Cmd+wheel or an explicit control; no single gesture alters both axes.

5. **Playhead centering hides upcoming context** (apps: Edit, Fairlight, Premiere)
   - Evidence: "it's much more important to see what's on the right than what's on the left side, since I edit and play the video from left to right." — https://forum.blackmagicdesign.com/viewtopic.php?f=33&t=121384
   - Agent-first verdict: ADAPT — Center-anchored zoom wastes half the viewport on already-reviewed material.
   - Rule for Baku: Playhead-anchored zoom puts the playhead at 25–33% from the left edge, leaving ≥60% of the viewport for upcoming shots; a one-click "recenter" is available.

6. **Vertical zoom loses the track you watch** (apps: Edit, Fairlight)
   - Evidence: "your audio tracks in the Edit page... will just all zoom relative to the top track, and thus you lose your place" — https://forum.blackmagicdesign.com/viewtopic.php?f=33&t=215059
   - Agent-first verdict: KEEP — Losing a stem lane while zooming breaks audio inspection.
   - Rule for Baku: Vertical zoom anchors on the hovered or selected lane; that lane stays within ±8 px of its prior screen y-position and cannot leave the viewport.

7. **Labels unreadable, track names vanish** (apps: Edit, Fairlight)
   - Evidence: "scale my tracks narrower... it would be fantastic to see my TRACK NAMES in any situation"; "no settings... to change the font size of the UI." — https://forum.blackmagicdesign.com/viewtopic.php?f=33&t=175314 ; https://www.allavio.com/blog/davinci-resolve/how-to-change-ui-text-size-in-davinci-resolve/
   - Agent-first verdict: KEEP — A director should never decode clipping or track identity.
   - Rule for Baku: At 1440×900, core labels are ≥12 px; shot/take IDs (e.g. S04/p2) and stem names (DX/MX/FX/AMB) remain fully visible at minimum lane height; only secondary titles may truncate.

8. **Chrome hides tracks and shrinks headers** (apps: Edit, Fairlight)
   - Evidence: "a lot of screen space used by things that I wish could be hidden... I can't see as many video tracks as I'd like" — https://forum.blackmagicdesign.com/viewtopic.php?f=33&t=134253
   - Agent-first verdict: ADAPT — Keep headers informative but compact; collapse tool chrome.
   - Rule for Baku: Track headers are 160–180 px wide, lanes use 24/36/56 px presets, and a collapse control hides non-navigation chrome; all four audio stems remain visible with zero vertical scrolling at 1440×900.

9. **Timecode and frame numbers disagree across tabs** (apps: Edit, Fusion, Cut)
   - Evidence: "Edit page displays time code, Fusion page displays frame numbers. How do i set it to be uniform?" — https://forum.blackmagicdesign.com/viewtopic.php?f=21&t=119411
   - Agent-first verdict: KEEP — Retake pins need one unambiguous coordinate.
   - Rule for Baku: Every navigation surface shows identical paired readouts, e.g. `01:02:14:07 · F1487`, and a copied context string uses the same pair; Scene workspace uses the same record-frame counter.

### Discarded as legacy NLE clutter
- Cut page dual-timeline and hardware search-dial assembly: the director scrubs one reconciled cut timeline, not two timelines built for trimming.
- Detail Zoom (zoom-to-clip) and dragging clip borders for trim handles/waveforms: shot-level selection and fixed stem lanes replace edit-detail zoom.
- Per-track audio hiding to free space for Fusion comps, and splitting a vertical toolbar by media browser vs timeline: Scene is a separate workspace, not a timeline mode.
- "Move playhead to cursor" hotkeys for placing edit points: the director pins notes to existing frames, never inserts cuts.
- Track-height locks (Micro–XL) and OS display-scaling workarounds for waveform visibility: Baku owns a fixed lane-height and type scale.
