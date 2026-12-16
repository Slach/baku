## Motion tokens
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| `SWIFT` | `Spring::new(0.22, 0.0)` in; `Spring::new(0.15, 0.0)` out (bounce 0; k 815.7→1754.6, c 57.1→83.8) | motion.rs:25 | dialogs/modals, switch thumbs, picker chevron, scrim |
| `SNAP` | `0.22` in; `0.16` out, bounce 0 | motion.rs:27 | pointer-opened popovers, pickers, dropdowns |
| `MENU` | `Spring::NONE` in; `0.18` out, bounce 0 | motion.rs:29 | context menus |
| `SETTLE` | `0.30` in; `0.24` out, bounce 0 | motion.rs:31 | sidebar glide, toasts |
| `DISCLOSURE` | `0.20` in; `0.15` out, bounce 0 | motion.rs:33 | feathered folds inside cards |
| `FOLD` | `Spring::new(0.24, 0.0)` both ways | motion.rs:36 | reflow inside overlays |
| `REDUCED` | `0.15` both ways, bounce 0 | motion.rs:38 | Reduce Motion opacity-only fade |
| `ENTER_SCALE` / `MODAL_RISE` / `POPOVER_TRAVEL` / `CORNER` | `0.96` / `6.0` / `4.0` / `0.12` | motion.rs:41,43,45,48 | start scale; modal rise; popover travel; anchor corner |
| `PRESS_SCALE` / `POP_PRESS` | `0.97` / `0.14` down, `0.22` up, bounce 0 | motion.rs:52,56 | tactile press |
| `LEAD` / `TRAIL` | `Spring::new(0.11, 0.0)` / `Spring::new(0.28, 0.0)` | motion.rs:59,63 | sliding selection edges (2.5× stretch) |
| Toast `STACK_SPRING` / `PULSE_SPRING` / `PULSE_SECS` | `SETTLE.enter` (`0.30`) / `Spring::new(0.16, 0.15)` (ζ 0.85, k 1542.1, c 66.8) / `0.22` s | toast.rs:27,29,31 | stack fan; repeat pulse bump |
| Copy morph `TICK_IN` / `TICK_OUT` / scale | `Spring::new(0.14, 0.0)` / `Spring::new(0.10, 0.0)` / `scale(0.6)` | copy.rs:20,23,24,46 | copy glyph → check |
| Hover motion | arrive `Anim::INSTANT`; leave `Curve::tween(0.10, Easing::EASE_OUT)` | theme.rs:317 | controls, copy button |

Springs map as ω=2π/duration, k=ω², ζ=1−bounce, c=2ζω (rune-motion/src/spring.rs:11-13,80-87).

### Behaviour & states
- All entrances/exits critically damped (`bounce = 0.0`); exits are 0.65–0.80× entrance duration, except `POP_PRESS` where down is faster than release and `MENU` where entrance is instant (motion_tests.rs:16-24,153-154).
- Anchors: start `0.12`, center `0.5`, end `0.88`; Bottom `(along,0)`, Top `(along,1)`, Right `(0,along)`, Left `(1,along)` (motion.rs:107-117).
- Popover starts 4 pt toward trigger: Bottom `(0,-4)`, Top `(0,4)`, Left `(4,0)`, Right `(-4,0)`; removal equals insertion so it shrinks back (motion.rs:122-141; motion_tests.rs:79).
- Modal panel scales `0.96` from center, rises `6.0`, same `SWIFT` as scrim; leaves sinking back (motion.rs:91-97).
- `MENU` inserts identity, removes scale `0.96` + opacity `0.0` toward anchor on `MENU.exit`; `shortcut_overlay` is `Transition::none()` (motion.rs:144-164).
- Reduce Motion: `tactile_press` returns `el` unchanged (motion.rs:69-71); overlays become `Transition::opacity().springs(REDUCED)`; menu removes opacity only (motion.rs:76-84,147-152; motion_tests.rs:121-127).
- Press is paint-only (no layout/hit change), `0.97` (motion.rs:65-73).

### How to reproduce
- Implement springs as physical mass-1 oscillators keyed by perceptual duration + bounce, not cubic-bezier; zero bounce everywhere listed.
- Apply asymmetric entrance/exit pairs per table; allow mid-flight retargeting (motion.rs:9-10).
- Compute popover transform origin and offset from side/alignment; keep insertion==removal effect.
- Suppress all scale/travel under Reduce Motion and disable press scaling.
- Use instant hover-in and a 0.10 s ease-out hover-out; press uses `POP_PRESS` pair.

## Fact row
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| Row metrics (Utility/Vault/Workspace) | `row_h_described 60/52/66`, `row_h_compact 28/26/30`, `row_px 16/14/20`, `row_py 8/6/10`, `row_gap 24/20/28` | theme/profiles.rs:6-26,29-49,52-72 | row geometry |
| Shell padding/height | `min_h(m.row_h_described)`, `px(m.row_px)`, `py(m.row_py + 2.0)`, `gap(m.row_gap)`, vertical centre | fact_row.rs:115-124 | row box |
| Stack/action gaps | `STACK_GAP 2.0`, `ACTION_GAP 2.0` | fact_row.rs:46,48 | label→value, trailing buttons |
| Label | `p.meta()` = 11 pt/440/12 lh, tracking `0.04` (`MICRO_TRACKING`); color `p.muted()` | fact_row.rs:112; theme.rs:344,419-420 | label |
| Value default | `p.row_title()` = 13/440/20, tracking `-0.04`; color `p.tone(Tone::Neutral)`=`text` | fact_row.rs:214-219; theme.rs:343,407-409,463-471 | fact value |
| Value mono/tabular | `p.mono()` = 12/400/18 mono font; `features("'tnum' 1")` | theme.rs:432-437; themes/opencode/src/lib.rs:229 | ids/numbers |
| OTP value | `CODE_SIZE 15.0`, `CODE_LINE 20.0`, `p.tabular(p.mono())`, `p.text()` | fact_row.rs:56-57,441 | one-time code |
| Copy/reveal glyph | `GLYPH 14.0`, `GLYPH_SLOT 16.0`; button `row_h_compact` square; radius `radii.sm`; focus `focus_ring(2.0, 0.0, border_focus)` | fact_row.rs:43-44,369-383 | row buttons |
| Copy colors | icon `icon_muted`; copied check `tone_mark(Success)` (#8de8b8 dark); label muted→success | copy.rs:166-170,197; color.rs:87 | copy affordance |
| Copy timing | morph `0.14/0.10`, `COPY_DURATION 1.2` s, secret clear `SECRET_CLEAR_AFTER 90` s | copy.rs:17,20-24; fact_row.rs:38 | copied state |
| Secret mask | `"••••••••••••"` (12 dots) | fact_row.rs:36 | hidden secret |
| OTP warning | `OTP_WARNING_SECS 5.0`; capsule `22`, track `28×4`, secs width `20` | fact_row.rs:40,51-54 | countdown |
| Disabled opacity | `DISABLED_ALPHA 0.45` | button.rs:46 | disabled copy button |

### Behaviour & states
- No fixed label column: label is stacked above value inside `words`, `.grow(1.0).shrink().min_w(0.0)` (fact_row.rs:106-113); value truncates by default (`truncate()`), `wrap(true)` switches to wrap (fact_row.rs:129-132,185-188).
- Row is static `role("group")`, `labelled_by(label)`, not focusable, no hover wash; only buttons take pointer/focus (fact_row.rs:11-12,115-118; fact_row_tests.rs:249-258).
- Copy creates `CopyButton` labelled `"Copy {label}"`, icon-only square by default, radius `radii.sm`, morphing glyph for `COPY_DURATION`, announces politely, pressed via `tactile_press` (fact_row.rs:84; copy.rs:178-223).
- Reveal button swaps `eye`/`eye_off` on same morph; accessible “Show/Hide {label}”; `keyboard_focus_only` (fact_row.rs:356-383).
- Secret copy uses `copy_secret(..., 90 s)`; custom copy runs after concealed write, so caller’s write wins (fact_row.rs:85-96).
- OTP countdown: accent at >5 s, warning at ≤5 s; fill width fraction remaining/period; seconds `ceil`, capsule height/radius `CAPSULE_H/2`; no blink/glow (fact_row.rs:452-495).

### How to reproduce
- Use a full-width row with 2 pt stacked label/value; no label column width. Reserve described-row min height and `+2` vertical padding.
- Truncate values with ellipsis unless `wrap`; support mono, tnum, and tone ink.
- Put actions right-aligned with 2 pt gaps; copy icon-only square equal to compact row height, 16 pt slot, 14 pt glyph.
- Morph glyph scale 0.6 on 0.14/0.10 springs, check in success green for 1.2 s; instant under Reduce Motion.
- Hide secrets with fixed 12 dots; copy raw value; for secrets clear clipboard after 90 s.

## Layout spacing & empty state
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| `COMPACT_NAV_WIDTH` / `STACKED_ROW_WIDTH` | `800.0` / `520.0` pt | layout.rs:14-15 | window `<800`: compact top nav; body `<520`: stacked settings rows |
| Layout measurement | `layout_with("window"…r[2] < 800)`, `layout_with("body"…r[2] < 520)` | layout.rs:19-22 | crossing-only rebuilds |
| Shell/chrome constants | `HEADER_H 48.0`, `PANEL_INSET 8.0`, `PANEL_RADIUS 10.0` | theme.rs:173,175,177 | header, panel |
| Empty emblem/measure | `EMBLEM 44.0`, `EMBLEM_RADIUS 12.0`, `GLYPH 20.0`, `MEASURE 300.0` | empty_state.rs:22-26 | emblem well, glyph, copy width |
| Empty rhythm | `EMBLEM_GAP 14.0`, `COPY_GAP 4.0`, `ACTION_GAP 16.0`, `PY 40.0`, `PX 24.0`, `CAP_H 18.0` | empty_state.rs:28-35 | spacing, keycap |
| Empty footer | row `gap(10.0)`, `center_y()`, `mt(16.0)` | empty_state.rs:97 | action + hint |
| Empty surfaces | emblem `SurfaceLevel::Card`, radius `12.0`; glyph `icon_muted` | empty_state.rs:83-84 | top-lit emblem |
| Empty typography | title `p.strong()`=13/530/20 tracking -0.04, `p.text()`; description `p.description()`=12/440/16, `p.muted()` | empty_state.rs:87-107; theme.rs:337,411-416 | title/description |
| Mini caps | tag font 11/530/12, small size `10.5`, lh `12`, inset `floor(h*0.25)`, gap `2` (<20h) | surface.rs:248-256 | shortcut hint |

### Behaviour & states
- Empty state is a centred `col`, `role("status")`, accessible `label = title`, full width, padding 24×40 (empty_state.rs:98-106); description centered, wrapped, `max_w(300)`.
- Title sits directly under emblem (emblem owns bottom margin 14); description `mt(4)`; footer only when action or hint exists (empty_state.rs:77-109).
- Hint renders `mini_caps` beside action; if present, state description becomes `"Shortcut ⌘ N"` (empty_state.rs:95-111).
- Breakpoints measured once at crossings using zero-capture closures; no rebuild within a bucket (layout.rs:3-4,17-22).

### How to reproduce
- Encode two width predicates (`window<800`, `body<520`) with cached layout reads.
- Center a 44 pt rounded-square card emblem with 12 pt radius, 20 pt muted glyph, 14 pt below.
- Set title strong 13/530, description 12/440 muted max-width 300, 4 pt under title.
- Add 16 pt gap before footer row containing action and 18 pt keycaps with 10 pt gap; outer padding 24 horizontal / 40 vertical.

## Toast
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| `DEFAULT_DURATION` / `TOAST_WIDTH` / `FALLBACK_HEIGHT` | `4.0` s / `356.0` pt / `54.0` pt (measured min `44.0`) | toast.rs:21,23,25,305 | auto-dismiss, card width, pre-layout height |
| `PULSE_SECS` / pulse scale | `0.22` s / `placement.scale * 1.028` | toast.rs:27,321-322 | repeat pulse |
| Insets | `inset_right 20.0`, `inset_bottom 20.0` | toast.rs:275-276 | bottom-right region pin |
| Card box | `w(356)`, `px(14)`, `py(12)`, inner `gap(10)`, `items_start`; copy col `gap(2)` | toast.rs:461-481,387-396 | card layout |
| Radius/deck | `p.m.radii.xl`; depth 0 `Overlay.fill`; dark depth1 `front.mix(bg_base,0.4)`, deeper `0.7`, alpha=`front.a` | toast.rs:506-524 | card corner/stack fill |
| Overlay fill/blur/rim | dark `#1d1d1f` alpha `0.98`; blur `14.0`; rim `.5` pt, dark top `.15`/bottom `.10`, light `.08`/`.13`; drops dark `(24,60,.56),(8,20,.38),(1,2,.42)` | surface.rs:60,76,96,103,118,127,133 | frosted toast shell |
| Icon/action/close | `ICON 16`, `ACTION_H 24`, `CLOSE 20`, `CLOSE_GLYPH 14`, `CONTROL_RADIUS 6`, `ACTION_LABEL 12/530/16` | toast.rs:33-39 | header controls |
| Action pill | `mt((line-24)/2)`, `px(10)`, fill dark-white `.08` hover `.14` (light `.05`/`.09`), rim `control_rim`, focus `2.0,1.0` | toast.rs:412-428; surface.rs:192-195 | inline action |
| Close button | `mt((line-20)/2)`, `mr(-(20-14)/2)`, hover `.08` light `.06` in dark, focus `2.0,0.0`, glyph `icon_faint` | toast.rs:441-457 | close affordance |
| Presence motion | `Transition::move_edge(Edge::Bottom).combined(Transition::opacity()).springs(motion::SETTLE)`; reduced `opacity().springs(REDUCED)` | toast.rs:492-496 | enter/exit |
| Slot transform | `pin(right 0,bottom 0)`, `offset(0,-lift)`, `origin(0.5,0.0)`, scale placement, opacity visible?1:0, motion `PULSE_SPRING` while pulsing else `STACK_SPRING` | toast.rs:326-336 | stacked deck |
| Collapsed peek | non-front cards `h(placement.height).clip_rounded(radius)`; content opacity 1 only front when collapsed | toast.rs:337-339,501-503 | card peeking |
| Announcement | Danger `LiveRegion::Assertive`; others `Polite`; text `"{title} — {description}"` or title | toast.rs:164-171 | a11y |

### Behaviour & states
- Push coalesces same `key`; repeat while front emits `ToastEffect::Pulse`, bump lasts 0.22 s with generation counter, cleared on tick (toast.rs:158-173,214-246).
- Hover expands stack and pauses timers; pointer-leave collapses and resumes; drag `Down` pauses/`Up` resumes; window hidden pauses, visible resumes (toast.rs:183-203,352-367).
- Action press runs handler then auto-dismisses card (toast.rs:280-281,429-434); close dismisses one (toast.rs:456).
- `duration(secs)` keeps only finite `secs > 0.0`, otherwise persistent; `persistent()` sets `None` (toast.rs:114-122,64-65).
- Front card role `status`, Danger role `alert`; title `strong` 13/530/20, desc/description `12/440/16`; mark sits on title’s first line (`size(16,title.line_px())`) (toast.rs:384-404).
- Glyphs: Success `CIRCLE_CHECK`, Warning `WARNING`, Danger `CIRCLE_X`, Accent/Neutral/Muted `INFO`; ink `icon_muted` for Neutral else `tone_mark` (toast.rs:531-544).
- Dark depth fills step toward `bg_base` (0.4 then 0.7) while retaining overlay alpha; light uses `layer_01`/`layer_02` (toast.rs:516-523).

### How to reproduce
- Pin a 356 pt stack 20 pt from bottom/right; cards rise from bottom edge + fade on 0.30 s in / 0.24 s out critically damped, reduced to 0.15 s fade.
- Implement deck: up to 3 peeking cards, front content only, back shells clipped to card radius; expand on hover and pause all timers (hover/pointer hold/window hidden).
- Use same-key coalescing into in-place update; trigger 1.028 scale bump on 0.16/0.15 spring for 0.22 s.
- Style card as Overlay glass `#1d1d1f@0.98`, blur 14, 0.5 pt top-lit rim, 14×12 padding, 10 pt inner gap, XL radius; dark shadows as listed.
- Place 16 pt tone icon on title line, action pill 24 pt high radius 6 with 12/530/16 label, 20 pt close button with 14 pt faint glyph; both use tactile press and keyboard-only 2 pt focus rings.
- Default auto-dismiss 4 s; action auto-dismisses after callback; Danger announces assertively.
