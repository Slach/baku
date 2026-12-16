## Audio lanes, mixers and loudness meters UX
1. **Mute/solo state hidden on other pages** (apps: Fairlight, Cubase)
   - Evidence: "Everything looked fine in the Edit page," yet muted tracks showed only in Fairlight; audio was missing after render. — https://forum.blackmagicdesign.com/viewtopic.php?t=146085
   - Agent-first verdict: KEEP — approving a render requires seeing agent-set mutes/solos, or missing audio gets misattributed.
   - Rule for Baku: Each lane header shows a MUTED/SOLOED/SOLO-SAFE chip; header shows "2 muted · 1 soloed" in amber; Commit is locked until cleared or explicitly overridden.
2. **Implied mute and solo-safe mimic real mute** (apps: Pro Tools)
   - Evidence: Soloing in SIP mode turns other mute buttons dark orange, an "implied mute"; soloing a vocal also mutes its reverb return. — https://www.soundonsound.com/techniques/pro-tools-solo-modes
   - Agent-first verdict: ADAPT — skip solo-mode lessons; tag implied silence with its soloed lane while keeping audio visible.
   - Rule for Baku: Non-soloed lanes stay at 35% opacity with tag "SILENT: solo on DIALOGUE"; hover names the soloed lane; never blank lanes.
3. **Loudness target is disconnected from the meter** (apps: Fairlight)
   - Evidence: User changed target from -24 to -18 LUFS, yet "the integrated loudness was the same as it was before," and was unsure how to hit spec. — https://forum.blackmagicdesign.com/viewtopic.php?f=21&t=92997
   - Agent-first verdict: KEEP — the target is a delivery contract; the meter must show distance from it.
   - Rule for Baku: Meter draws a target tick and delta chip: "TARGET -23.0 LUFS (EBU R128) · I -23.8 · Δ -0.8"; red when |Δ| > 0.5 LU; target changes are revisioned.
4. **Bare LUFS hides its measurement window** (apps: Logic, Pro Tools, mastering meters)
   - Evidence: User asks whether "LUFS" means integrated, since people "almost never specify" short-term, long-term or integrated. — https://www.kvraudio.com/forum/viewtopic.php?t=510124
   - Agent-first verdict: KEEP — the window changes what the number means for director and agent.
   - Rule for Baku: Never render bare "LUFS": label window ("I LUFS full cut 00:00–02:14", "S LUFS 3s", "M LUFS 400ms", "TP dBTP max") and show MONO/STEREO/5.1 beside every value.
5. **LUFS and dBTP treated as one target** (apps: broadcast mastering meters, Pro Tools)
   - Evidence: User at -23 LUFS with -3.5 dBTP asks how to reach -1 dBTP while keeping LUFS fixed; replies debate compression. — https://www.kvraudio.com/forum/viewtopic.php?t=472936
   - Agent-first verdict: KEEP — loudness compliance and peak safety are independent pass/fail checks.
   - Rule for Baku: Two separate readouts, never one bar: "I -23.2 LUFS vs -23.0 target: PASS" and "TP max -0.4 vs -1.0 dBTP ceiling: FAIL +0.6 dB"; link each to offending timecode.
6. **Loudness meters are dim or get clipped** (apps: Nuendo 14, Cubase)
   - Evidence: Nuendo 14 user: "To read it comfortably, I have to brighten my display every time"; Nuendo 13 was "bold and clear". — https://forums.steinberg.net/t/loudness-meter-is-painful-to-read-in-nuendo-14/980149
   - Agent-first verdict: KEEP — readability is functional in a dark 1440x900 console.
   - Rule for Baku: Values use ≥22px tabular numerals at ≥7:1 contrast on #0E1116; under 180px panel height collapse to "I -23.1 Δ +0.4 · TP -1.2", never clip fields.
7. **Quiet waveforms look muted; zoom is hidden** (apps: Fairlight, Resolve Edit, Audition)
   - Evidence: Fairlight user: "it looks like there are muted parts, while these parts are only quiet"; waveform zoom hides in View, greyed out on Edit. — https://forum.blackmagicdesign.com/viewtopic.php?t=136970
   - Agent-first verdict: KEEP — vanishing waveforms hide quiet dialogue and false-flag silence.
   - Rule for Baku: Lanes ≥44px with a -48 dBFS visibility floor and -24/-12/-6 dBFS grid; quiet audio keeps a visible envelope. Only real mute/silence gets hatched "MUTED"; view gain gets a "+6 dB VIEW" badge.
8. **Ducking graph lacks threshold and gain curve** (apps: Fairlight)
   - Evidence: User says the ducking graph always sits above the threshold, so music ducks at maximum; knobs do not change when it ducks. — https://forum.blackmagicdesign.com/viewtopic.php?p=1085608
   - Agent-first verdict: KEEP — steering requires seeing how much music drops under dialogue.
   - Rule for Baku: Ducked lanes draw a gain-reduction band (0 to -18 dB), dialogue phrase markers, badge "DUCK ×4 ← DIALOGUE"; inspector lists trigger, threshold, max reduction; preview without committing.
9. **Overlapping clips both play but look single** (apps: Reaper)
   - Evidence: User: "If I have two items on the same track and I drag one on top of the other, reaper plays both"; wants only the top item heard. — https://www.tapatalk.com/groups/prorecordingworkshop/overlapping-items-mixes-them-t19392642.html
   - Agent-first verdict: ADAPT — takes become exclusive p1/p2/p3; only true layered stem overlaps need exposure.
   - Rule for Baku: Takes never stack; p1/p2/p3 is single-select. Overlapping stem clips split into sub-lanes within 64px, summed meter, "×2 both audible" chip; click lists every source.
### Discarded as legacy NLE clutter
- Solo-mode switching (SIP etc.) and manual solo-safe routing (Pro Tools): routing is the agent's job; the console only explains silence.
- Track Waveform Zoom menus and shortcut hunting (Fairlight/Resolve): fixed legible defaults; zoom is an explicit view toggle.
- Reaper free-item positioning, auto-crossfade-on-drag and take-stacking edits: editing craft, outside watch/inspect/steer.
- Per-plugin GUI scaling and view modes (Youlean): meters sit in fixed console regions, not floating plugin windows.
- Faders, pan, EQ, dynamics chains and codec/export settings: mix craft and delivery config, outside director review.
