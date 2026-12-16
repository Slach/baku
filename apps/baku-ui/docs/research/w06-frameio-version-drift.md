## Frame.io & Adobe Review: Annotation Pitfalls for an Agent-First Console

1. **Notes buried or lost across version stacks** (apps: Frame.io, Vimeo Review)
   - Evidence: The Frame.io API returns comments only for "the most recent asset in a Version Stack"; older versions needed a separate workaround. — https://forum.frame.io/t/version-stack-comments-not-returning/2626
   - Agent-first verdict: KEEP — an agent committing r26→r27 will detach any note not explicitly bound to a revision.
   - Rule for Baku: Every retake note is keyed `(revision, shot, take, frame)`; no note can exist without a visible revision chip; selecting a note switches monitor and timeline to that revision.

2. **Review links hide which version is shown** (apps: Frame.io)
   - Evidence: Project-view links shared all versions while player-page links shared only the current one; "This inconsistency caused confusion and hampered workflows around sharing the right thing to clients." — https://updates.frame.io/sharing-version-stacks-for-review-83439
   - Agent-first verdict: ADAPT — Baku should make revision context explicit instead of inheriting it from share-link origin.
   - Rule for Baku: A persistent `r26` chip sits beside the program monitor and opens the revision switcher; every note card shows `from r26`; compare mode labels both panes `r26` and `r27`.

3. **Imported notes drift to wrong frame after edits** (apps: Frame.io, Premiere Pro)
   - Evidence: "Imported comments arrive with fixed timecode positions. After notes have landed, any trim, ripple or retime can slide the underlying picture away from those positions." — https://sharedsequence.com/workflows/frame-io-v4-premiere-pro-review-version-stacks-comment-reimport/
   - Agent-first verdict: KEEP — agent edits shift shots between revisions, so raw timecodes are unsafe anchors.
   - Rule for Baku: Notes anchor to shot+take+frame plus a thumbnail hash; when r27 shifts the mapped frame, show amber "Re-anchor?" with old/new thumbnails before applying.

4. **Panel sync reverts or deletes existing markers** (apps: Frame.io V4 Premiere panel)
   - Evidence: "Sequence markers are getting modified/moved in my sequence when I load the frameIO comments panel on a previously uploaded export." — https://community.adobe.com/bug-reports-728/frame-io-v4-keeps-overwriting-comments-markers-in-premiere-pro-pro-1332248
   - Agent-first verdict: ADAPT — never let polling or a side panel mutate committed review state.
   - Rule for Baku: Notes and checkpoints are append-only; only explicit user action changes state; any agent or sync update writes a revision-tagged event in the activity log.

5. **Completed notes vanish and replies bypass filters** (apps: Frame.io, Adobe Acrobat)
   - Evidence: Frame.io help states "Replies will not populate in any filtering, sort, and search actions"; Acrobat users likewise could not re-show finished comments. — https://help.frame.io/en/articles/9105278-comments-panel-overview
   - Agent-first verdict: KEEP — directors need trustworthy open/fixed counts after every agent pass.
   - Rule for Baku: States are `Open`, `Fixed in rNN`, `Won't fix`; resolved notes remain visible dimmed, never hidden by default; filter chips show counts; replies inherit and follow their parent's state.

6. **Resolution state unavailable to automation** (apps: Frame.io API)
   - Evidence: Developer forum confirms no API method to mark comments complete and completion status is not returned with comment data. — https://forum.frame.io/t/comments-marked-as-complete/2625/1
   - Agent-first verdict: KEEP — console and agent must share one authoritative triage state.
   - Rule for Baku: Copy-context payload includes note ID, state, `resolvedInRevision`, author, and anchor; every state toggle emits an event visible in the revision log.

7. **Overlays and popups obscure the frame** (apps: Frame.io)
   - Evidence: Reviewer complaint: "The moment the video plays, its always clean with no overlays. The control blocks the video… at the bottom." — https://forum.frame.io/t/video-review-floating-control-popup/3370/1
   - Agent-first verdict: KEEP — the image is primary; annotations are secondary evidence.
   - Rule for Baku: `Clean` toggle (key `C`) hides pins, boxes, and selection outlines; playback shows no overlay except a 1px frame edge; annotations render only while paused with a note selected.

8. **Per-comment alerts create notification overload** (apps: Frame.io)
   - Evidence: With ~50 projects and 12 staff, "everyone receiving an email or notification for every comment… would be overwhelming"; no per-project API preference exists. — https://forum.frame.io/t/filtering-and-managing-notifications/3163
   - Agent-first verdict: ADAPT — replace inbox volume with one in-console activity digest.
   - Rule for Baku: Collapse notes into one digest row per revision/agent run; interrupt only for failed renders, approval requests, or @mentions; bell count shows unread digest groups, not raw comments.

9. **Review-encode offsets undermine timecode trust** (apps: Frame.io, review players)
   - Evidence: "Review encodes can contain leaders, bars, black, burned-in timecode, slates, or pre-roll that shift the player's zero relative to the edit timeline." — https://new-cinema.com/en/glossary/editing/frame-io/
   - Agent-first verdict: KEEP — agent renders may include slates or leaders, making timecode references ambiguous.
   - Rule for Baku: Display both `r26 · S04 · F0128` and render TC; store frame rate and offset; copy-context always emits revision, shot, take, frame number, and fps.

### Discarded as legacy NLE clutter
- NLE marker import/export and CSV/XML round-trips: Baku's timeline is read-only; the agent consumes notes via revision events, not sequence-marker sync.
- Version-stack drag-and-drop reordering and manual stacking: committed revisions are immutable; the console lists them chronologically.
- Share-link distribution controls (passphrases, download blocking, watermarks, embeds): client-delivery plumbing, not watching or steering work.
- Comment copy/paste between assets and upload/cancel/Media Encoder handoffs: render-farm plumbing and legacy editor tasks; retakes stay pinned to their shot and take.
