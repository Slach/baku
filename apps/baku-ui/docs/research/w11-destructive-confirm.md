## Destructive Action Safety for Render Jobs

1. **Bare Esc or single key stops hours of render** (apps: Blender, After Effects)
   - Evidence: "I have just lost 35 precious hours rendering because of this and I not even realized when." — https://blenderartists.org/t/a-complain-about-esc-stop-rendering/546656
   - Agent-first verdict: KEEP — a director scrubbing while a farm renders is one stray keypress from losing hours.
   - Rule for Baku: While any job renders, Esc, Space and Backspace never stop it; Stop is a labeled button with an 800 ms hold or dialog; Esc only closes menus.

2. **Cancel hidden in overflow while credits burn** (apps: Topaz Studio Astra, Vercel 2020)
   - Evidence: User burning tokens could not find cancel; staff said it sits in a three-dot menu and delivers "no partial file." — https://community.topazlabs.com/t/education-how-to-cancel-a-render-in-topaz-studio-astra/101347
   - Agent-first verdict: ADAPT — hiding Stop prevents accidents but traps users watching credits burn; deliberate friction beats obscurity.
   - Rule for Baku: Every active Farm job row shows a labeled Stop button (min 32×32 px) without opening overflow; hover/focus reveals "Pause after frame".

3. **Cancel conflates pause, stop, and discard outputs** (apps: RebusFarm, After Effects)
   - Evidence: "The cancel option completely stops the whole rendering process of the job in the render cloud and cannot be undone. The already-used RenderPoints will not be reimbursed." — https://rebusfarm.net/render-farm-knowledge-base/how-to-use-the-controlcenter
   - Agent-first verdict: ADAPT — compute loss differs from metadata deletion; stopping point and kept outputs must be explicit.
   - Rule for Baku: Three actions: "Pause after current frame", "Stop and keep 246/600 frames", "Stop and discard unfinished"; only discard is red; dialog states kept frames and credits.

4. **Generic "Are you sure?" dialogs train click-through** (apps: Apple system apps, Outlook)
   - Evidence: Apple HIG: "Avoid displaying alerts for common, undoable actions, even when they're destructive." — https://developer.apple.com/design/human-interface-guidelines/alerts.md
   - Agent-first verdict: ADAPT — routine reviewing and annotating need no modal; only irreversible loss of compute or takes does.
   - Rule for Baku: Modal confirmation only for Stop/discard, bulk take deletion and revision rollback; scrubbing, pins, copying frame context and take switching are immediate.

5. **Dialog hides what is lost and defaults to danger** (apps: YouTube Studio, generic web apps)
   - Evidence: NN/g: with bare "Are you sure you want to do this?" "the only sensible reaction is ... hit Yes without further thinking." — https://www.nngroup.com/articles/confirmation-dialog/
   - Agent-first verdict: ADAPT — copy must name shot, take, revision and frame cost, not ask for trust.
   - Rule for Baku: 420 px dialog: "Stop SH-042 · r27 · p2 at frame 318?" Body: "Keeps frames 1–317. Loses 283 frames (~18 min)." Default focus/Enter = "Keep rendering"; destructive never primary.

6. **Destructive button placed beside primary controls** (apps: Sonos, dense toolbars)
   - Evidence: "Confirmatory and destructive actions should be far apart... use additional redundant visual signals." — https://www.nngroup.com/articles/proximity-consequential-options/
   - Agent-first verdict: KEEP — Play/Pause and Stop share transport and Farm cards, so separation must be spatial and visual.
   - Rule for Baku: Transport holds Play/Pause only; Stop sits at job/right edge, ≥32 px away, as outlined neutral icon+label "Stop…"; red only in confirm; never icon-only.

7. **Type-the-name confirmation misapplied to routine stops** (apps: GitHub, admin consoles)
   - Evidence: "Typing works as a guard for one resource, and it fails as a pattern." — https://rahdar.dev/reference/adr/0186-destructive-actions-are-confirmed-by-press-and-hold
   - Agent-first verdict: ADAPT — keep typed confirmation for purging one irreversible take/revision, not time-critical or bulk stops.
   - Rule for Baku: Typed confirmation only for "Delete take permanently" or "Purge revision history"; Stop job and bulk stop use count-labeled hold-to-confirm; never typing for Stop.

8. **Hold-to-confirm lacks progress, labels, keyboard fallback** (apps: custom hold buttons, kiosks)
   - Evidence: "A screen reader in browse mode activates a button with a bare click, which cannot hold." — https://featurelibrary.com/parts/hold-to-confirm/
   - Agent-first verdict: ADAPT — hold suits deliberate Stop but traps users unless visibly a hold and operable by keyboard/SR.
   - Rule for Baku: Label "Hold to stop"; 800 ms fill ring, 150 ms grace; release/slide-off/Esc aborts; tap hints; Space/Enter offers equivalent dialog; SR announces result; 44 px target.

9. **Undo toast cannot undo killed render hours** (apps: Gmail, Linear)
   - Evidence: Gmail's "Undo" is a chosen 5–30 second send-cancellation period, not post-delivery recovery. — https://support.google.com/mail/answer/2819488?co=GENIE.Platform%3DDesktop&hl=en
   - Agent-first verdict: ADAPT — borrow the pre-commit delay for Stop; keep Linear-style undo only for pins, notes and revision metadata.
   - Rule for Baku: Stop opens a 3 s pre-stop state: "Stopping after frame 247 · Keep rendering"; expiry persists frames and logs stop. No "Undo" for stops; undo only for retake pins/notes.

### Discarded as legacy NLE clutter
- Codec-specific partial-file caveats (GOP/H.264 versus image sequences): farm internals; directors need kept/lost frame counts, not codec settings.
- ESC keymap toggles and user preferences: legacy Blender keymap customization; Baku uses one fixed safe interaction model.
- Command-line rendering and render-border compositing hacks: manual workarounds for non-resumable renders; Baku checkpoints automatically.
- "Danger Zone" settings layout and typing workspace names to delete an account: account-admin patterns, not job-control surfaces.
