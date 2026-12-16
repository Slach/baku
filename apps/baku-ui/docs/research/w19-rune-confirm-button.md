## Step 1 — ConfirmButton state machine and visuals

### Exact tokens

| token/name | exact value | file:line | used for |
|---|---|---|---|
| `ARMED_SECS` | `4.0` (f64 seconds on `Tx::clock`) | crates/anomaly-rune-ui/src/confirm_button.rs:34 | timeout to auto-disarm |
| `MORPH` | `Spring::new(0.24, 0.0)` | confirm_button.rs:36 | width, corners, fill, rim, label roll |
| `ConfirmState` | `#[default] Idle` \| `Armed { until: f64 }` | confirm_button.rs:39-45 | two-step state |
| `ButtonSize::Regular` | height `28.0` (kit large), padding_x `12.0`, radius `p.m.radii.md` (`6.0` Utility / `7.0` Vault, Workspace) | button.rs:213-243; button_tests.rs:178; profiles.rs:26,49,72 | resting size |
| armed radius | `height / 2.0` → `14.0` px capsule | confirm_button.rs:192 | armed capsule corner |
| `DISABLED_ALPHA` | `0.45` | button.rs:46 | disabled layer opacity |
| focus ring | `focus_ring(2.0, 0.0, k.c.border_focus)` (dark focus `0x8fb9f7`) | confirm_button.rs:200; color.rs:79 | keyboard focus |
| Neutral dark material | fill `0x262628`, hover `0x2f2f32`, pressed `0x212123`, rim `white.alpha(0.14)` / `white.alpha(0.07)`, contact `black.alpha(0.32)`, ink `c.text_base` | button.rs:97-107 | Idle |
| Danger material | fill `signal.alpha(0.12)`, hover `wash_step(0.12,0.18)`, pressed `wash_step(0.12,0.22)`, rim `signal.alpha(0.30)` top / `signal.alpha(0.18)` bottom in dark (reversed in light), no glint/contact, ink `mix_srgb(c.danger.fg, white, 0.25)` in dark | button.rs:119-138,160-169 | Armed |
| danger colours (dark) | ink/fg `0xfc9382`, signal/icon `0xeb5a46`; light fg `0x7f1f29`, signal `0xd0121c` | color.rs:89,100 | armed danger wash/rim/ink |
| `danger_at_rest` | ink = `k.c.danger.fg` | confirm_button.rs:136-140,169 | destructive resting label |
| press scale/motion | `PRESS_SCALE 0.97`; in `Spring::new(0.14, 0.0)`, out `Spring::new(0.22, 0.0)` | motion.rs:52-56,68-73 | `tactile_press` |
| label font | `p.strong()` — 13/530/20 | theme.rs:411-413; confirm_button.rs:173 | label text |
| armed label default | `"Confirm {lowered verb}?"`, trims trailing `…`, lowercases first char unless second char is uppercase (acronym preserved) | confirm_button.rs:233-244; confirm_button_tests.rs:78-85 | "Delete"→"Confirm delete?" ("SSH keys" keeps caps) |

### Behaviour & states

- Idle: plain Neutral `Button`; first press calls `ConfirmState::press(now, tx)`: arms to `until = now + ARMED_SECS` and `tx.wake_at(until)`, returns `false` (no confirm) (confirm_button.rs:54-58,80-91).
- Armed: second press with `now < until` sets `Idle`, returns `true`, runs `on_confirm`; the button rests again (confirm_button.rs:82-85,210-213). A late press after deadline without a tick re-arms afresh rather than confirming (confirm_button.rs:78-79; tests:53-58).
- Timeout: `tick(now)` returns `true` only when `now >= until`, disarming; polling idle never requests a frame (confirm_button.rs:70-75; tests:43-50).
- Disarm triggers: Escape (`on_escape` → `disarm`), focus lost (`on_focus_lost` → `disarm`), timeout; no pointer-leave handler exists (confirm_button.rs:218-228). `disarm()` returns whether it was armed (62-66).
- Disabled: `disabled(true)` suppresses arming (`armed = is_armed && !disabled`), not focusable, `layer_opacity(DISABLED_ALPHA)` (confirm_button.rs:162,193-195).
- Keyboard: focusable, `keyboard_focus_only()`; Escape disarms; activation follows button press. Tests confirm `Key::Escape` disarms with zero confirms (confirm_button.rs:198-199; tests:137-146).
- Accessibility: row `role("button")`, `label(shown)`; inner RollingText `a11y_hidden()`; armed adds `description("Press again to confirm.")`; arming press announces `"{confirm_label} Press again to confirm."` via `tx.announce(..., LiveRegion::Assertive)` (confirm_button.rs:172-189,201-216).
- Morph: width (`width_leads`), corners, fill, rim and RollingText roll share `MORPH`; under `p.reduced_motion` spring is `Spring::NONE` so change lands at once; RollingText also gets `reduced_motion` (confirm_button.rs:170-176).

### How to reproduce

- Keep host-owned state `{Idle, Armed{until}}` ticked from poll hook; timers on same clock as presses.
- First click arms only; second inside 4.0 s fires exactly once; expired press re-arms.
- Morph width on `Spring::new(0.24, 0.0)` with width-led layout so 12 px side padding holds while label grows.
- Swap Neutral charcoal to danger wash/rim/ink and spring radius from `radii.md` to `height/2`.
- Roll label in place: "Delete" → "Confirm delete?", acronym-aware, custom `confirm_label` supported.
- Listen Escape and blur to disarm immediately; do not disarm on pointer leave.
- Expose role button, dynamic name, armed description, and assertive live announcement on arming.
- Disabled dims to 0.45, blocks focus/press and never shows armed.
- Under Reduce Motion skip springs (instant); keep press scale 0.97 only when motion allowed.

## Step 2 — DecisionCard settle guard

### Exact tokens

| token/name | exact value | file:line | used for |
|---|---|---|---|
| `DEFAULT_SETTLE_SECS` | `0.4` s | decision/settle.rs:10 | approval armor window (longer than double-click/auto-repeat) |
| `SettlePhase` | `Idle` \| `Armed { attempt: Attempt, ready_at: f64 }` \| `Ready` | settle.rs:14-20 | guard state |
| `SettleEvent` | `Arm { now }` \| `Due { attempt, now }` \| `Reset` | settle.rs:23-28 | transitions |
| `SettleEffect` | `WakeAt(f64)` | settle.rs:31-34 | caller passes to `Tx::wake_at` |
| `with_duration` validation | finite and `>= 0.0`, else default `0.4` | settle.rs:57-61; tests:95-111 | custom duration |
| `MODAL_RADIUS` | `14.0` | modal.rs:27 | card corner |
| header rhythm | `HEADER_TOP 22.0`, `BODY_BOTTOM (20.0, 22.0)`, `FOOTER (14.0, 8.0)` | decision.rs:40-42 | card spacing |
| `HAIRLINE` | `0.06` (white dark / black light) | decision.rs:46,451-455 | separators/footer rule |
| `FACT_LABEL_RANGE` | `(64.0, 148.0)`, fallback `104.0` | decision.rs:49-50 | fact label column |
| `WELL` / `WELL_LINES` | `(0.18, 0.035)` black; 6 lines | decision.rs:52-53 | unverified note well |
| candidate selected | wash `(0.16, 0.10)`, rim `(0.50, 0.34)` accent alphas | decision.rs:55-56 | selected candidate |
| card title font | `15/560/21` dark (`600` light), tracking `-0.16` | modal.rs:53-56,98-101 | heading |
| settle description | `"Available in a moment."` | decision.rs:393 | disabled approve while settling |

### Behaviour & states

- `SettleGuard::new` starts Idle, closed, remaining `0.4`; `tick` before deadline returns false; at `ready_at` becomes Ready; ready ticks request no frames (settle.rs:51-55,99-103; tests:19-42).
- `arm(now)`: non-finite clock keeps Idle; otherwise gets fresh `Attempt` from `Seq`, sets `ready_at = now + secs`, emits `Effects::one(SettleEffect::WakeAt(ready_at))` (settle.rs:68-75). Re-arming a Ready guard re-closes it; stale attempts ignored (tests:44-62).
- `Due` advances to Ready only if attempt matches and `now >= ready_at`; `Reset` → Idle; reset closes a Ready guard (settle.rs:76-84; tests:64-81).
- `remaining(now)` clamps `(ready_at - now)` to `0..secs`; Idle/non-finite shows full secs; Ready shows 0 (settle.rs:115-121; tests:83-93).
- `DecisionCard::can_approve()` requires `settle_ready != Some(false)` and, if candidates exist, `selected` matches a candidate id; default approve label "Approve", tone Primary, deny "Deny"; Escape triggers `on_deny` (decision.rs:255-265,302-311,378-398; tests:137-146,226-254,258-262).
- Approve while settling: disabled, not focusable, opacity `DISABLED_ALPHA`, description "Available in a moment."; presses ignored, deny never waits (decision.rs:392-393; tests:226-254).
- Unfocused prompt: with `on_focus_arm`, approve stays pressable (`layer_opacity 1.0`), description "Activates the prompt first."; press focuses/arms guard instead of approving; next press inside settle ignored, after settle answers (decision.rs:223-241,384-390; tests:405-425).
- Candidate keyboard: Down/Right and Up/Left wrap, Home/End jump (modifier keys ignored); rows role radio with `position_in_set`, list role radiogroup default label "Choices" (candidates_label override), card default "alertdialog" (decision.rs:200-214,358-376,406-418).

### How to reproduce

- Gate approval for 0.4 s after prompt appears; render approve disabled/dimmed 0.45 with "Available in a moment.".
- Track timer attempts so replaced/reset prompts invalidate older timers; wake at `now + 0.4`.
- Poll `tick(now)` for one frame only when becoming ready.
- Deny is always enabled; Escape yields deny.
- Require a valid selected candidate when candidates exist.
- For unfocused windows, first approve press focuses and starts the 0.4 s settle instead of approving; keep button at full opacity with description "Activates the prompt first.".
- Build three-zone card: header (emblem 34×34 radius 9, title, subtitle, status), verified facts card with 0.5 pt rim and 8 px row padding, recessed unverified well (black alpha 0.18, warning glyph, max 6 lines), optional radiogroup, footer tray hairline/14 px top padding/8 px gap; radius 14.
