## Dailies/review tools

1. **Compare panes hide which take gets annotated** (apps: Frame.io V4, ShotGrid)
   - Evidence: In split view, "watching the right-hand film or discussing its defect does not establish where the comment will be attached." — https://imagild.com/en/guides/frameio-comparison-feedback-attached-wrong-asset
   - Agent-first verdict: KEEP — compare views separate playback focus from note target, so notes land on the wrong take.
   - Rule for Baku: Every note composer shows a fixed destination chip (`r27 › SH040 › p2 › f1042`); the active pane has a 2px amber border and darker inactive pane; posting is disabled while destination is "unset".

2. **Notes say "frame 1001" but frames drift** (apps: RV/Screening Room, review players)
   - Evidence: "Upon transcode to mp4/webm proxies by shotgun the track is stripped"; Screening Room playback "ends playback at frame 1052 (the last frame is duplicated)." — https://community.shotgridsoftware.com/t/timecode-tracks-and-swapping-from-streaming-to-local-shotgun-media/3481
   - Agent-first verdict: KEEP — proxy/source frame offsets make frame-accurate notes lie.
   - Rule for Baku: Anchor every retake to `{revision, shot, take, frame, sourceFPS, sourceStartFrame}`, never seconds; show source frame and timeline frame side by side; when a proxy has a different start frame than the source, display a persistent "PROXY OFFSET +N" badge.

3. **Frame counts wrong at non-integer rates** (apps: Vimeo Review, generic web players)
   - Evidence: "A 29.97fps video counted as 30fps ends up 3.6 seconds off after an hour." — https://blog.youvico.com/en/posts/why-frame-numbers-drift-29-97-fps/
   - Agent-first verdict: KEEP — dailies mixes 23.976/24/25/29.97 sources.
   - Rule for Baku: Frame number = floor(source time × source actual rate), computed from the file's real rate; test: a 29.97 clip at 1:00:00 must resolve to frame 107892, not 108000.

4. **Old notes are stranded or silently carried forward** (apps: Vimeo Review, Wipster, SyncSketch)
   - Evidence: "Every timestamped comment from v1 and v2 is stranded on the old link." — https://vimeo.com/product/private-review-links-for-agencies
   - Agent-first verdict: ADAPT — revision-bound notes are right, but an agent commits r27 and must reconcile r26 notes explicitly.
   - Rule for Baku: Notes stay on their revision; unresolved r26 notes appear on r27 as grey "carried from r26" ghost pins linked to their r26 frame, with an explicit "Re-anchor to r27" action; never re-timestamp silently.

5. **Side-by-side compare loses frame sync** (apps: RV)
   - Evidence: Comparing clips starting 1001 and 990, "it will always compare frame 1001 of A to frame 990 of B." — https://community.shotgridsoftware.com/t/comparing-versions-broken-in-rv-2022-3-0-not-in-sync-anymore/16165
   - Agent-first verdict: KEEP — takes p1/p2/p3 rarely share a start frame.
   - Rule for Baku: Compare aligns by source frame number by default, with a visible offset readout (`A 1001–1050 · B 990–1060 · aligned@1001`); offer a manual "align starts" toggle; scrubbing either pane moves both.

6. **Compare cannot show earlier feedback** (apps: ShotGrid)
   - Evidence: Request to see prior versions' feedback while reviewing a new version: "it's hard to tell what version you are looking at in comparing version windows." — https://community.shotgridsoftware.com/t/comparing-feedback-from-version-to-version/20457
   - Agent-first verdict: KEEP — the core question is "did the agent fix r26's notes?"
   - Rule for Baku: Each compare pane has a permanent revision label and note count; the inspector lists r26 notes with status (`open / addressed / regressed`), and clicking one seeks both panes to that note's frame.

7. **No take/version grouping per shot** (apps: SyncSketch)
   - Evidence: Version stacks requested in 2020 remain "under review" in 2026; an animator wrote "not having versioning might force us to use a different solution." — https://feedback.syncsketch.com/feature-requests/p/version-stacks
   - Agent-first verdict: KEEP — dailies need takes and revisions grouped per shot.
   - Rule for Baku: Shots row nests takes `p1/p2/p3` under the shot; switching revision (`r26 ⇄ r27`) keeps the same shot/take selected; no take exists as a loose row or file name.

8. **Auto-switching compare layouts disrupts review** (apps: SyncSketch, RV tile mode)
   - Evidence: "If when reviewing something is automagically switching around how you review it may become difficult." — https://feedback.syncsketch.com/feature-requests/p/top-to-bottom-compare-mode
   - Agent-first verdict: ADAPT — useful layouts, but never automatic during a review pass.
   - Rule for Baku: Compare defaults to a vertical wipe (top/bottom) for 16:9 inside the 1440×900 program monitor, with a manual SIDE/WIPE/TILE toggle that persists across shots and never changes by itself.

9. **Note handoff drops attachment, recipient, or annotation** (apps: ShotGrid, ftrack Review, Loom)
   - Evidence: In ShotGrid, changing the addressed artist after creation failed ("they don't get it"), and "attachments from transferred review notes are deleted if the version…" — https://community.shotgridsoftware.com/t/how-can-i-forward-client-notes-to-artist/15351
   - Agent-first verdict: KEEP — a pinned retake is only useful if its full context survives the handoff.
   - Rule for Baku: Each retake is one immutable record `{id, revision, shot, take, frame, stem, text, author, createdAt}`; "Copy for agent" emits that exact structured block; reassigning an owner never deletes or resends attachments; trimming/recut marks affected pins "orphaned" with a link to the old revision rather than dropping them (cf. Loom: "Comments on trimmed parts are lost" — https://jira.atlassian.com/browse/LOOM-634).

### Discarded as legacy NLE clutter
- External share-link settings (passwords, expiry, watermarks, link rollover) from Vimeo and Wipster — irrelevant when the only reviewer is the director and the agent writes revisions internally.
- Vimeo/Wipster client-approval workflow and accountless client commenting — no clients; director steers an agent, not external stakeholders.
- Frame.io/Premiere comments-marker overwriting and Resolve/Premiere timeline sync bugs — editorial-app integration, not a director console concern.
- Folder/filename versioning ("final_v2_APPROVED") and codec/encoding settings — obsolete once revisions are first-class `r26 → r27` records.
- File review of PDFs/images and whiteboard sketch exports — outside shot/take/audio-stem review.
