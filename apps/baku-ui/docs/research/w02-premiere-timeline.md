## Premiere Pro timeline navigation pitfalls

1. **Off-screen playhead snaps the view back** (apps: Premiere Pro)
   - Evidence: Users complain that stopping playback or clicking elsewhere makes the timeline jump back to the playhead — https://community.adobe.com/questions-729/major-timeline-problem-with-premiere-2023-following-playhead-1395486
   - Agent-first verdict: KEEP — a director scrubbing an agent's render must not lose the region under review.
   - Rule for Baku: Playback never recenters the timeline. If the playhead leaves the viewport, keep the view fixed and show an edge chip ("Playhead 00:42:10 →"); clicking it centers once. Ruler clicks never recenter.

2. **Zoom anchor flips between pointer and playhead** (apps: Premiere Pro)
   - Evidence: After v24.4, Alt+scroll "zooms to a totally different timeline area than the usual mouse pointer/playhead." — https://community.adobe.com/questions-729/p-alt-scroll-zoom-behaves-different-on-v24-4-0-1411648
   - Agent-first verdict: KEEP — unpredictable zoom destroys spatial memory when comparing takes.
   - Rule for Baku: Wheel/trackpad zoom always anchors at the pointer; +/− anchors on the pinned shot, else the playhead. Keep the anchored frame within 2px of its screen x and show an anchor tick during zoom. Fit = whole film; Fit Shot = pinned shot.

3. **Scrubbing silently changes the selection** (apps: Premiere Pro)
   - Evidence: Clicking the time-number strip "then HIGHLIGHTS a clip on V1", replacing the clip the editor had selected — https://creativecow.net/forums/thread/premiere-pro-101-question-how-to-get-out-of-the/
   - Agent-first verdict: ADAPT — selection is inspection, not edit setup, so scrubbing must never rewrite the review target.
   - Rule for Baku: Moving the playhead never changes the pinned shot, take, or stem. Only an explicit click on a shot card or lane selects; pinned context persists across playhead moves and panel switches, with X to unpin.

4. **Mode-free drag makes scrub and trim collide** (apps: Premiere Pro)
   - Evidence: "When I click the start or end of a clip, usually by accident, a red 'square bracket' appears." — https://community.adobe.com/t5/premiere-pro-discussions/what-is-the-red-bracket-at-the-ends-of-clips/td-p/12191740
   - Agent-first verdict: ADAPT — directors never trim, so shot bodies should not conceal destructive edges.
   - Rule for Baku: Only the ruler strip starts a scrub-drag. Shot and lane bodies have no trim handles or move-drag; dragging across bodies only box-selects for bulk retake notes. Never show a mutation cursor.

5. **Mute/solo state hides in tiny icons** (apps: Premiere Pro)
   - Evidence: User asks: "Have the entire track look different when Mute, Solo, or Toggle Track Output is changed" — https://community.adobe.com/feature-requests-730/highlight-entire-track-somehow-when-mute-solo-or-toggle-track-output-1327379
   - Agent-first verdict: ADAPT — audio audition states matter, but icon-only feedback is easy to miss.
   - Rule for Baku: Muted lane dims waveform and clips to 45% and shows a "MUTED" badge in the lane header. Soloed lane gets a 2px amber left rail while other lanes dim to 35%; both persist at collapsed height.

6. **On/off states differ by one faint line** (apps: Premiere Pro)
   - Evidence: Sync-lock icons are confusing because "a really small line across the icon is all that separates them." — https://community.adobe.com/feature-requests-730/please-color-code-toggle-sync-lock-1328665
   - Agent-first verdict: ADAPT — the same low-contrast toggle risk applies to lane and take visibility.
   - Rule for Baku: No toggle relies on glyph detail alone. Each shows text plus shape plus color: ON = filled pill ("S" or "ON"), OFF = outlined neutral pill; contrast ≥3:1, verified in dark and dimmed states.

7. **Collapsed lanes drop names and waveforms** (apps: Premiere Pro)
   - Evidence: When lanes collapse, editors "can no longer see both waveforms AND audio file names". — https://community.adobe.com/feature-requests-730/24-5-0-collapsed-audio-tracks-can-t-see-waveform-and-audio-file-name-1327574
   - Agent-first verdict: KEEP — dialogue/music/sfx/ambience identification is the audio lane's core job.
   - Rule for Baku: At the 28px minimum lane height, the 64px sticky header keeps its name and solo/mute buttons, and a 12px waveform sparkline stays visible; names truncate with ellipsis and reveal fully on hover/focus.

8. **Labels reveal less as you zoom in** (apps: Premiere Pro)
   - Evidence: Marker labels show less detail: "when zooming into the timeline you see even less of the infos." — https://community.adobe.com/bug-reports-728/marker-name-comment-cuts-off-in-timeline-1331674
   - Agent-first verdict: KEEP — shot/take identity must be readable at every scale.
   - Rule for Baku: Label detail is monotonic with width: under 64px show shot number + color chip; 64–160px add take badge (p1/p2/p3); above 160px add title and revision tag (r27). Zooming in never hides a visible label.

9. **Fast wheel input slams to maximum zoom** (apps: Premiere Pro)
   - Evidence: With Alt+scroll, a slightly fast scroll "resets itself to the max zoom in." — https://community.adobe.com/questions-729/p-alt-scroll-zoom-behaves-different-on-v24-4-0-1411648
   - Agent-first verdict: KEEP — a review scrubber must be predictable under trackpad inertia.
   - Rule for Baku: Each wheel notch changes zoom by at most 1.25×, accelerates linearly over 3 notches, clamps at min/max, and preserves the anchored frame's screen x within 2px. No overshoot.

### Discarded as legacy NLE clutter
- Trimming, rolling edits, ripple modes, and sync lock: media-timing edits agents own; the director only annotates revisions.
- Track targeting and source patching: these route human insert/overwrite edits; Baku commits whole revisions, so there is no insert model.
- Wrench-menu timeline preferences and Lumetri-triggered selection-follows-playhead: manual editor configuration and effect-stack side effects do not belong in a fixed director workspace.
- Custom track-header icon layouts and repeated clip-marker labels: built for manual cutting; Baku uses a fixed inspector and persistent pinned retake notes.
