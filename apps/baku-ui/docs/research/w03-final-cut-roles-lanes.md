## Final Cut Pro: magnetic timeline, roles & audio lanes

1. **Clips reflow under your eyes** (apps: Final Cut Pro)
   - Evidence: Critics call the magnetic timeline a "pro-sumer gimmick" and complain clips get "sucked back into their incorrect places"; even fans concede "you will despair, you will hate it, that is until it clicks." — https://creativecow.net/forums/thread/magnetic-timeline-is-a-joke-want-an-option-to-turn/ ; https://creativecow.net/forums/thread/solution-to-the-inconvenient-magnetic-timeline/
   - Agent-first verdict: ADAPT — spontaneous reflow is exactly what a reviewer cannot afford mid-scrub.
   - Rule for Baku: Timeline never auto-reflows. Agent edits arrive as a discrete diff (r26→r27) with added/removed/moved badges; geometry changes only on an explicit revision switch.

2. **Overlapping SFX explode lanes into mush** (apps: Final Cut Pro X)
   - Evidence: "Show Audio Lanes" "explodes the related Audio Role so you can see all the clips assigned to that role"; a sceptic of dense mixes says "The magnetic timeline just makes a mess of things." — https://larryjordan.com/articles/final-cut-pro-x-the-basics-of-roles/ ; https://creativecow.net/forums/thread/this-doesnt-seem-possible-in-fcp-x/
   - Agent-first verdict: ADAPT — fixed stems beat per-role subtracks that grow without bound.
   - Rule for Baku: Four fixed lane rows (Dialogue/Music/SFX/Ambience), fixed row height. When >3 SFX overlap at a frame, collapse to a "+k" cluster pill; clicking it opens the Audio inspector list. SFX lane never exceeds 3 sub-rows at 1440x900.

3. **One fill cannot carry two roles** (apps: Final Cut Pro)
   - Evidence: "Audio role always takes over the color"; a moderator replies "We should be able to see both video and audio role colors." — https://fcp.co/forum/4-final-cut-pro-x-fcpx/38032-video-role-colors-not-shown-would-like-them-for-auditions ; a commenter confirms "audio color took preference over video color" before 10.8 — https://larryjordan.com/articles/use-roles-to-find-clips-faster-in-apple-final-cut-pro-10-8/
   - Agent-first verdict: ADAPT — precedence bugs spent years hiding take/video state.
   - Rule for Baku: Clip fill hue encodes stem only. Take or shot state uses a 4px left-edge stripe plus a text badge; never a second hue.

4. **Silent auto-role guesses mislabel clips** (apps: Final Cut Pro X)
   - Evidence: "when it isn't sure, it assigns it to the 'Dialogue' Role"; users are baffled by auto subroles like "Music-1" they cannot delete. — https://larryjordan.com/articles/fcp-x-10-3-understanding-roles-and-lanes/ ; https://larryjordan.com/articles/final-cut-pro-x-the-basics-of-roles/
   - Agent-first verdict: ADAPT — an agent's stem guess must be visible, not laundered into fact.
   - Rule for Baku: Every stem chip shows state: confirmed (solid) vs guessed (dotted outline + "guessed" label). Unassigned clips show an "unassigned" chip and never default into Dialogue.

5. **Finding anything needs a hidden index** (apps: Final Cut Pro X)
   - Evidence: Timeline Index "is closed by default"; users want it floating and exportable ("if only you could export the index list"). — https://larryjordan.com/articles/final-cut-pro-x-mysteries-of-the-timeline-index/
   - Agent-first verdict: ADAPT — search-list is primary for reviewers, not an optional panel.
   - Rule for Baku: A persistent filter/search strip sits above the timeline; typing a shot ID, take or retake keyword dims non-matches within one frame. Inspector lists stay in sync with timeline selection; exporting the list (JSON/CSV) is one click.

6. **Two cursors: skimmer vs playhead** (apps: Final Cut Pro X)
   - Evidence: "What are these two double yellow playhead lines mean?" — answer: left is playhead, right is skimmer; another user says skimming is "driving me nuts" and persists with the blade tool. — https://creativecow.net/forums/thread/double-yellow-playhead-lines/ ; https://creativecow.net/forums/thread/turn-of-skimming-in-fcpx-timeline/
   - Agent-first verdict: ADAPT — dual-cursor ambiguity is worse when the agent can also move the playhead.
   - Rule for Baku: One playhead only. Hover shows a ghost frame with a "preview — not current" tag; hover never plays audio or moves the playhead. Sound and program monitor update only on click, drag, or Space.

7. **Timecode buried, dynamic and low-contrast** (apps: Final Cut Pro X)
   - Evidence: "no way to see both the timecode and your In/Out duration. It's infuriating"; the duration sits at the bottom in "dark gray text on a gray background... what a terrible place to put it." — https://creativecow.net/forums/thread/seeing-time-of-clip-in-browser-before-adding-to-ti/
   - Agent-first verdict: KEEP — exact frame reference is the console's core output.
   - Rule for Baku: Fixed header/monitor block shows revision, shot, take, current timecode + frame number, and shot duration at ≥16px tabular numerals, contrast ≥7:1. Copy-context always emits `(rev, shot, take, frame)`.

8. **Long-timeline navigation lagged a decade** (apps: Final Cut Pro)
   - Evidence: automatic timeline scrolling "has been a top request for at least the last ten years." — https://larryjordan.com/articles/timeline-scrolling-comes-to-final-cut-pro-plus-other-new-features/
   - Agent-first verdict: ADAPT — the agent works ahead of the director, so the view must not be yanked.
   - Rule for Baku: Off-screen agent activity appears as an edge marker ("agent at 00:14:22") plus a Follow toggle; the viewport only scrolls automatically while Follow is on, and Follow suspends on any manual scrub.

9. **Clip names sit on top of waveforms** (apps: Final Cut Pro)
   - Evidence: an editor asks to hide track names because "the track name is right in the way" of the waveform. — https://larryjordan.com/articles/hiding-clip-names/
   - Agent-first verdict: ADAPT — shot/stem identity must stay legible inside a 24px lane.
   - Rule for Baku: Name renders on a dedicated ≥14px top strip above the waveform, ellipsized; full name appears on hover/focus. Text never overlaps waveform pixels.

### Discarded as legacy NLE clutter
- Magnetic timeline editing tools (Position tool, blade, ripple/trim, "sucked back" workarounds): Baku's director never edits clips, only watches and steers.
- Roles as export-stem/submixing machinery and compound-clip role mixing: pipeline plumbing; the console only reads the resulting stems.
- Timeline appearance preferences (filmstrip vs list, clip height shortcuts, thumbnail density): legacy authoring customisation, irrelevant to a review surface.
- Timeline Index caption spelling/timing editing and text-marker editing: annotation in Baku is retake notes pinned to context, not title or caption authoring.
