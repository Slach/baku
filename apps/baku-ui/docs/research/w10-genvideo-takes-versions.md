## Generative video/audio tools: queues, takes and review

1. **Progress bars lie about stalled jobs** (apps: Sora, Pika)
   - Evidence: “progress stayed at 0 the entire time, then jumped straight to 100” after a 3h23m wait — https://community.openai.com/t/sora-2-api-jobs-stuck-at-progress-0/1386034
   - Agent-first verdict: ADAPT — the console must expose queue health without pretending it can measure it.
   - Rule for Baku: never render a percentage unless the backend supplies a real progress event; otherwise show `queued / running / stalled` plus elapsed time and last heartbeat, and switch to “stalled” after 2× that model’s normal duration.

2. **Long jobs cannot be cancelled** (apps: Sora API)
   - Evidence: “I can’t even kill the jobs, they return an HTTP 400: ‘Video is still being processed’” — https://community.openai.com/t/sora-2-api-jobs-stuck-at-progress-0/1386034
   - Agent-first verdict: KEEP — directors must be able to stop waste even when the farm cannot.
   - Rule for Baku: every Farm row has Cancel; clicking it sets `cancel requested` immediately, and a job that finishes anyway lands in Takes marked “cancelled late” rather than vanishing.

3. **Users retry and pile up duplicate jobs** (apps: Pika, Sora)
   - Evidence: Pika advice is “Start the job and come back later; results land in Library”; Sora users were “burning tokens trying to regenerate” — https://www.tryorbye.com/products/pika/issues/slow-high-demand
   - Agent-first verdict: ADAPT — a console removes the retry reflex by making jobs persistent.
   - Rule for Baku: header shows active job count; resubmitting an identical prompt+shot while a job is queued opens a confirm dialog naming the existing job.

4. **Failed generations still burn credits** (apps: Kling, Runway)
   - Evidence: “Failed Video Generations Still Consume Paid Credits With No Automatic Refund”; users report multi-day manual ticket fights — https://saasflags.com/products/kling-4-0-kling-ai-video-generator/complaints
   - Agent-first verdict: KEEP — invisible credit loss destroys trust in a render farm.
   - Rule for Baku: each job shows a hold → charge → refund ledger line; failed/cancelled jobs display refund status (`auto`, `pending`, `denied`) and total spend per shot is visible in the inspector.

5. **Regenerate replaces the approved take** (apps: ElevenLabs Studio)
   - Evidence: “If you prefer an earlier generation, you can restore this by clicking Restore previous generation” — https://elevenlabs.io/docs/help-center/product/studio/studio/what-is-generation-history-in-studio
   - Agent-first verdict: ADAPT — history exists but is buried per item and restoration is manual.
   - Rule for Baku: regenerating always appends a new take; an approved take is locked with a visible lock badge and cannot be overwritten—only superseded by an explicit “approve” action.

6. **History is partial and deletion is permanent** (apps: ElevenLabs Studio, Descript)
   - Evidence: ElevenLabs notes deleted takes “cannot be recovered”; history excludes imported audio, effects and video — https://note.com/saas2026/n/n21a17a16d0a0?hl=en
   - Agent-first verdict: KEEP — every artifact a director reviews needs provenance.
   - Rule for Baku: takes are append-only (archive, never delete); each take stores revision, shot, model, prompt/settings and source assets, and imported stems appear in the same lane history.

7. **Restore rolls back the whole project** (apps: Descript)
   - Evidence: “Restoring a version affects all compositions in the project” — https://help.descript.com/working-in-projects/version-history
   - Agent-first verdict: ADAPT — revisions are snapshots, but directors need shot-level granularity.
   - Rule for Baku: revisions are immutable snapshots; restoring offers “this take”, “this shot” or “entire revision”, and the confirmation lists every shot that will change.

8. **Variant sprawl hides what actually improved** (apps: AI image tools; Midjourney)
   - Evidence: users “change several words at once, generate again, and forget which detail caused the improvement”; advice: “Pin a baseline” — https://www.sitepoint.com/community/t/how-should-an-ai-image-tool-present-prompt-comparisons-without-overwhelming-users/490569
   - Agent-first verdict: KEEP — take comparison is the core review act.
   - Rule for Baku: one baseline take can be pinned per shot; other takes show a diff chip list (changed params/prompts only) and side-by-side compare for two selected takes, with unchanged fields collapsed.

9. **Review notes lack exact coordinates** (apps: ElevenLabs workflow)
   - Evidence: author records “End of notes in Chapter 2, just before the subtitle switch” so someone can find the spot — https://note.com/saas2026/n/n21a17a16d0a0?hl=en
   - Agent-first verdict: ADAPT — prose notes become actionable only when pinned.
   - Rule for Baku: a retake note always stores `(revision, shot, take, frame)` and lane/stem; “copy context” emits that tuple plus timecode, and notes render as markers on the ruler.

### Discarded as legacy NLE clutter
- Trim/ripple/effect-stack and keyframe editing: none of the sources raised them; directors steer agents, they do not hand-edit.
- Descript transcript/script correction and export replacement flows: useful for text-based editing, irrelevant to watching takes.
- Aspect-ratio, style preset and seed controls as primary UI: reproducibility belongs behind “details/copy context”, not in the review surface.
- Midjourney Fast/Relax GPU-hour pricing tactics: billing optimization, not a director-facing interaction; only queue transparency matters.
- Multi-result count selectors (1–4 per run): farm configuration, not review UI; Baku only needs to display returned takes.
