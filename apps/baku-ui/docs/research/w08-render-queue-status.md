## Long-running render / export queue UX

1. **100% but still "Rendering" with output on disk** (apps: Deadline, Media Encoder)
   - Evidence: Tasks sit at "progress is stuck at 100% with a complete rendered output, but is not able to complete" — https://forums.thinkboxsoftware.com/t/33851
   - Agent-first verdict: KEEP — 100% is a liars' milestone; the real boundary is verified output committed to the revision.
   - Rule for Baku: Split "Encoded" from "Verified + committed": row shows 100% → Verifying → Done (r27). If 100% persists >60s, flip amber "Verifying stalled", show last log line, offer Retry verify.

2. **Bare percentage bar frozen at 0% while frames advance** (apps: Blender, Media Encoder, Resolve)
   - Evidence: "During final render animation frames are changing, yet progress bar stays at 0%" — https://projects.blender.org/blender/blender/issues/134070
   - Agent-first verdict: KEEP — directors judge motion, so a static bar reads as a hung job.
   - Rule for Baku: Every running job shows frame counter `f042/180`, ticking current-frame timer, worker name, and one live event ("writing EXR"). Bar is frames-completed / total-frames, never sampler heuristics.

3. **Confident ETA off by 100x** (apps: Blender, Media Encoder, Resolve)
   - Evidence: "I got an ETA of over 4000s for a scene that took 40s to render in the end." — https://projects.blender.org/blender/blender/pulls/134524
   - Agent-first verdict: ADAPT — ETAs are useful only when derived from measured, similar work.
   - Rule for Baku: Show "Estimating" plus elapsed for the first 3 frames, no ETA. Then show a range (P50–P90); hide ETA when spread >2x; update at most every 5s and label "est."

4. **Hidden modal stall looks identical to slow rendering** (apps: After Effects, Resolve)
   - Evidence: "confirm After Effects isn't waiting on a modal... the plugin can't render while AE is blocked." — https://docs.lottiefiles.com/en/integrations/after-effects/06_export/exporting-compositions-as-lottie
   - Agent-first verdict: KEEP — unattended jobs fail on prompts no one sees.
   - Rule for Baku: Stall watchdog: no frame or log change for 90s → Running flips to Stalled (amber) with "last output 2m ago", inline log tail, and Nudge / Retry range / Cancel. Blocking prompts surface as "waiting on: <prompt>".

5. **Failure with no error, or missing output, counted complete** (apps: Deadline, Flamenco)
   - Evidence: "We had a job fail on our render farm with no errors... no errors were cleared either." — https://forums.thinkboxsoftware.com/t/job-failed-with-no-errors/9580
   - Agent-first verdict: KEEP — "Done" must mean the artifact exists, not that a process exited.
   - Rule for Baku: Done requires artifact check: expected frame count and non-zero files present. Failed rows never appear empty; show "No error captured" plus worker-log tail and the failed frame range.

6. **Cancel button dead when job is hung** (apps: Resolve, Adobe Media Encoder)
   - Evidence: "I cannot ever cancel renders unless they are working perfectly. The stop button... just never works" — https://forum.blackmagicdesign.com/viewtopic.php?p=835213&t=157385
   - Agent-first verdict: KEEP — a cancel that only works on healthy jobs is useless exactly when needed.
   - Rule for Baku: Clicking Cancel immediately enters "Cancel requested" with a spinner and timestamp; after 10s show "Force stop worker". Hold-to-confirm (600ms) while running, never hover-revealed or bound to Esc.

7. **Cancelling locks the app until restart** (apps: Resolve)
   - Evidence: "Resolve says job cancelled but I can't do anything other than quit... all options are grayed out." — https://forum.blackmagicdesign.com/viewtopic.php?f=21&t=86210
   - Agent-first verdict: KEEP — steering must stay available after a cancel.
   - Rule for Baku: Cancel is job-scoped and never modal: UI stays interactive, slot frees, row settles to Cancelled with "partial: 42/180 frames on disk" when applicable.

8. **No completion signal or run summary** (apps: Resolve, Blender, Deadline)
   - Evidence: "DaVinci Resolve doesn't notify you when renders complete—you have to watch the progress bar" — https://constantworkflow.bearblog.dev/render-notification-watcher/
   - Agent-first verdict: KEEP — the director steps away; the console must report back.
   - Rule for Baku: Finish or fail fires a persistent notification and a "Since you left" card: revision, shots rendered/failed, wall time, loudness result, output path, one Review failed action. Never a transient toast.

9. **Stale statuses that need manual refresh** (apps: Flamenco, Deadline)
   - Evidence: cancel-requested/requeuing linger longer than they should, "requiring a refresh of the jobs page in order to display properly" — https://projects.blender.org/studio/flamenco/issues/104478
   - Agent-first verdict: KEEP — a stale "cancelling" row invites duplicate cancels and retakes.
   - Rule for Baku: Transitional states (cancel-requested, requeuing, verifying) show a live "updated Ns ago" counter, auto-resolve within 5s of server ack, and display a reconnect banner instead of silently freezing.

### Discarded as legacy NLE clutter
- Codec/bitrate/template pickers and "match source" render settings: render-farm configuration is the agent's job; the director only reviews the result.
- Toggling clips on/off on the timeline to get past a stalled frame: an editor's workaround; Baku should re-render the failed shot/frame range server-side.
- Cache-clearing, pause-and-resume, image-sequence workarounds and "render in place": operator remedies for human editors, not steering controls.
- Taskbar progress glow and app-specific desktop chimes: OS chrome, replaced by in-console notification and persistent summary.
- Watch folders, batch presets and drag-reordered queue priority: human queue management the agent schedules.
