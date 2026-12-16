## Segmented control (`segmented.rs`)
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| Track height | `p.m.row_h_compact`: Utility `28.0`, Vault `26.0`, Workspace `30.0` | `segmented.rs:332`, `theme/profiles.rs:15,38,61` | Groove height |
| Track inset | `INSET = 2.0` | `segmented.rs:44` | Padding around groove; `inner_h = height − 2×INSET` |
| Track radius | `p.m.radii.md`: `6.0` / `7.0` / `7.0` | `segmented.rs:432`, `theme/profiles.rs:26,49,72` | Groove corner (continuous) |
| Thumb height/radius | `inner_h = height − 2.0×INSET`; `inner_r = max(md − 2.0, 0.0)` = `4.0`/`5.0`/`5.0` | `segmented.rs:333-334` | Raised pill |
| Segment padding | `segment_px`: `8.0` / `8.0` / `12.0`; compact `COMPACT_PX = 3.0` | `segmented.rs:47,289-291`, `theme/profiles.rs:22,45,68` | Side padding |
| Groove fill/border/shadow (dark) | Fill `BLACK α0.24`; rim width `RIM = 0.5`, top `BLACK α0.34`, bottom `WHITE α0.07`; inset shadow `y 1.0, blur 2.0, BLACK α0.32` | `segmented.rs:425-436`, `surface.rs:127` | Recessed track |
| Groove fill/border/shadow (light) | Fill `BLACK α0.045`; top `BLACK α0.09`, bottom `BLACK α0.035`; inset shadow α`0.07` | `segmented.rs:429-436` | Recessed track |
| Thumb fill (dark) | `WHITE α0.14` (`PILL_DARK`); glint inset shadow `y 0.5, WHITE α0.09` (`PILL_GLINT_DARK`) | `segmented.rs:54-55,444,455-462` | Metal pill |
| Thumb fill (light) / rim | `bg_base`; rim `control_rim`: dark top `WHITE α0.12`/bottom `WHITE α0.06`; light top `BLACK α0.09`/bottom `BLACK α0.17` | `segmented.rs:443,451`, `surface.rs:192-195` | Pill lift |
| Thumb shadows (dark / light) | Lift `y 2.0, blur 5.0, BLACK α0.20`/`α0.06`; contact `y 1.0, blur 1.5, BLACK α0.36`/`α0.08` | `segmented.rs:445,452-453` | Raised contact |
| Label selected | `row_title` + `strong` weight = `13.0 / 530 / lh 20.0 / tracking −0.04`; ink `text_base` (`#fafafa` dark) | `segmented.rs:373-374,419-420`, `theme.rs:407-413`, `themes/opencode/src/lib.rs:218-219`, `theme.json:2336` | Selected ink/type |
| Label unselected | `row_title` = `13.0 / 440 / lh 20.0 / tracking −0.04`; ink `text_muted` (`#aeaeae` dark) | `segmented.rs:373-374`, `themes/opencode/src/lib.rs:218`, `theme.json:2337` | Unselected ink/type |
| Sliding springs | `LEAD = Spring::new(0.11, 0.0)`; `TRAIL = Spring::new(0.28, 0.0)`; disabled dim `0.45` | `segmented.rs:51,463`, `motion.rs:59,63` | Leading/trailing edge motion |
| Hover-out / focus | `Anim::INSTANT`, `Curve::tween(0.10, Easing::EASE_OUT)`; ring `2.0`, offset `0.0`, `border_focus` (`#8fb9f7` dark / `#3673cb` light) | `segmented.rs:49,389-393`, `color.rs:133-135` | Hover/focus |

### Behaviour & states
- Pill shares the selected segment’s grid cell; selected pill sits exactly on its segment from frame 1 (`segmented.rs:345-346`, `segmented_tests.rs:184-190`). Width modes: `Fit` hugs labels; fixed `Points(w)` shares equally if labels fit (`room = w − 4.0`), otherwise equal shares clipping evenly; `Fill` equal shares (`segmented.rs:300-323`).
- Pointer pick glides with leading edge on `LEAD` and trailing edge on `LEAD`/`TRAIL`; it stretches mid-flight then settles whole (`segmented.rs:10-12,463`, `segmented_tests.rs:210-237`). Reduce Motion sets `Spring::NONE` (`segmented.rs:463`).
- Keyboard lands in the pressed frame with `tx.instant()`; focus follows selection (`segmented.rs:94-99,275-279`). `→/↓` next, `←/↑` previous, wrap; `Home` first, `End` last; `Space`/`Return` current; RTL mirrors horizontal arrows; modified keys and `Tab` pass through (`segmented.rs:120-147`).
- Unselected live segments get `group_color(text_base)` and animate instant-in / `0.10s` ease-out-out (`segmented.rs:377-393`); selected segments are 530 weight and `text_base`; unselected are 440 weight and `text_muted`.
- Whole-control `disabled` dims pill and labels by `0.45`, removes pointer, Tab and key handling (`segmented.rs:348,353,398,410`). Per-segment disable dims only that label, skips it in pointer/keys; an off selected segment keeps the pill (`segmented.rs:224-225,254-256,398-399`).
- Focus ring is keyboard-only, 2.0 width, 0.0 offset, rounded to `inner_r` (`segmented.rs:386-390`).

### How to reproduce
- Draw a continuous-rounded recessed track at `row_h_compact × track width`, radius `md`, with 2.0 inner padding and dark fill `BLACK 24%`, top `BLACK 34%`/bottom `WHITE 7%` 0.5 rim and `0 1 2 BLACK 32%` inset shadow.
- Place the thumb in the selected segment’s grid cell, height `track−4`, radius `max(md−2,0)`, continuous corners.
- Fill thumb dark with `WHITE 14%`; add top-lit `WHITE 12%→6%` 0.5 rim, `0 2 5 BLACK 20%` lift, `0 1 1.5 BLACK 36%` contact and `y 0.5 WHITE 9%` inset glint.
- Animate thumb position/size by springing left edges on `0.11s/0.0 damping` and right edges on `0.28s/0.0 damping`; skip springs for keyboard picks and Reduce Motion.
- Set labels Inter-like `13pt`, selected `530`/`text_base`, unselected `440`/`text_muted`, technical tracking `−0.04`, line-height 20.
- On unselected hover, brighten instantly toward `text_base`, then fade back over `0.10s ease-out`.
- Use 2pt focus ring at 0 offset in `#8fb9f7` only for keyboard focus.
- Dim disabled items to 45%; skip disabled segments for clicks/arrows and remove the whole control from Tab when disabled.

## Status pill (`status_pill.rs`)
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| Sizes | Regular `PILL_H = 20.0`; compact `COMPACT_H = 16.0`; `min_w = h` | `status_pill.rs:21-22,133-135` | Pill geometry |
| Padding/gaps | Regular `PX = 8.0`, dot gap `5.0`; compact `5.0`, gap `4.0`; with dot left padding `px − DOT_OPTICAL = px − 1.0` | `status_pill.rs:26-31,136-138` | Text/dot layout |
| Radius | `h / 2.0` | `status_pill.rs:140` | Fully round pill |
| Dot | `6.0 × 6.0`, radius `DOT/2 = 3.0`, fill `colors.dot` | `status_pill.rs:24,127-129` | Leading status mark |
| Label | `tag()` = `11.0 / 530 / lh 12.0 / tracking +0.04`; compact size `10.5`; optional `'tnum' 1` | `status_pill.rs:33,124-126`, `theme.rs:423-437`, `themes/opencode/src/lib.rs:222` | Pill copy |
| Semantic colours | `state.icon.alpha(WASH=0.08)` fill; `callout_rim(state.border)`; ink `state.fg`; dot `state.icon` | `status_pill.rs:50-56`, `color.rs:21,63-69` | Accent/Success/Warning/Danger |
| Neutral / Muted | Neutral fill `tint(0.06, 0.05)`, ink `text()`; Muted fill `tint(0.045, 0.035)`, ink `muted()`; rim `control_rim`; dot `tone_mark` | `status_pill.rs:57-63`, `surface.rs:241-242` | Quiet pills |
| Role inks / dots (dark) | Success `#8de8b8`/`#46c97f`; Warning `#fcbe54`/`#f0b429`; Danger `#fc9382`/`#eb5a46`; Info `#8cb8ff`/`#5b8def` | `color.rs:85-91` | Ink / dot |
| Role inks / dots (light) | Success `#1d6746`/`#04a341`; Warning `#7c4b02`/`#c27c08`; Danger `#7f1f29`/`#d0121c`; Info `#2558b8`/`#086feb` | `color.rs:96-102` | Ink / dot |
| Rim | `border_gradient(RIM=0.5, top, bottom)`; semantic `callout_rim` lifts dark `0.12` white/settles `0.10` black; light `0.30`/`0.06` | `status_pill.rs:143`, `surface.rs:127,231-235` | Top-lit hairline |

### Behaviour & states
- Default tone `Muted`, no dot, non-tabular, regular height (`status_pill.rs:81-89`).
- Optional `dot(true)` adds a 6pt circle; optical compensation reduces left padding by 1pt. Optional `tabular(true)` adds `'tnum' 1`; `compact(true)` switches to 16pt/5pt/4pt/10.5pt (`status_pill.rs:102-126`).
- Verified constraints: `/Muted` ≥3.0 WCAG, all others ≥4.5 and `|Φ|≥55`; fill alpha ≤`0.08`; wash contrast over card ≤1.2; top rim lighter than bottom; dot contrast ≥3.0 (`status_pill_tests.rs:12-49`).

### How to reproduce
- Draw a full-radius pill, height 20 (compact 16), minimum width equal to height, continuous corners.
- Use horizontal padding 8/5, gap 5/4, and reduce left padding by 1 when a dot is present.
- Set text at 11pt/530/lh12/letter-spacing +0.04 (compact 10.5), optional tabular figures.
- For semantic tones, wash fill with role signal at 8% alpha, 0.5 rim gradient from `callout_rim(border)`, role ink for text, role signal for 6pt dot.
- For Neutral use white α0.06 dark/black α0.05 light fill, `text_base`; Muted α0.045/α0.035 fill, `text_muted`, `control_rim`.
- Keep semantic dark ink/dot hex pairs above; do not reuse ink as dot.

## Keycaps (`keycaps.rs`)
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| Sizes | Small / Large: height `22.0`/`28.0`; skirt `1.5`/`2.0`; face radius `4.0`/`5.0`; face px `6.0`/`8.0`; legend `11.0`/`13.0`, weight `400.0`, lh `14.0`/`16.0` | `keycaps.rs:26-64,90-102` | Key geometry/type |
| Derived geometry | `face_h = height − rim − skirt`; `travel = skirt − rim`; `cap_radius = face_radius + rim`; `tray_radius = cap_radius + tray_pad`; `button_radius = tray_radius + focus_pad`; `tray_h = height + 2×tray_pad` | `keycaps.rs:47-48,67-88` | Concentric stack |
| Nested radii (Small) | cap `4.5`, tray `7.5`, button `9.5`; tray height Small `28.0`, Large `34.0` | `keycaps.rs:117-123` | Compile-checked values |
| Kit constants | `KEYS { rim: 0.5, gap: 3.0, tray_pad: 3.0, focus_pad: 2.0 }` | `theme.rs:236` | Cap/tray spacing |
| Cap material (dark) | Cap top `layer_03.mix(layer_04, 0.35)`, bottom `bg_deep`; face `bg_base.mix(layer_01, 0.6)`; ink `text_base.mix(text_faint, 0.15)`; rim top `light(0.13)`, bottom `light(0.0)`; contact `0.8`, cast `0.5` | `keycaps.rs:157-167` | Dark key palette |
| Cap material (light) | Cap top `white`, bottom `layer_04.mix(text_faint, 0.28).mix(warning.fg, 0.05)`; face `layer_02.mix(warning.bg, 0.35)`; ink `text_base.mix(text_muted, 0.15)`; rim `white`→`dark_a(0.08)`; contact `0.2`, cast `0.12` | `keycaps.rs:168-178` | Light key palette |
| Face paint | Fill `face`; vertical gradient `light(0.03 − 0.03×pressed)` → `dark_a(0.02 + 0.06×pressed)`; min width `min_width − 2×rim`; h `face_h`; px `face_px` | `keycaps.rs:224-234` | Key face |
| Cap paint/rim/shadows | Padding `x rim`, top `rim`, bottom `skirt − travel`; radius `cap_radius`; fill `cap_bottom`, gradient `cap_top→cap_bottom`; border width `min(hair, rim)`, rim gradient; shadow `(0.5,0.5,dark_a(contact))`; box shadows `(y skirt, blur 2×skirt, cast×(1−pressed))` and `(y rim, blur 2.0, cast×pressed)` | `keycaps.rs:240-255` | Skirt and elevation |
| Press springs | `KEY_DOWN = Spring::new(0.08, 0.0)`; `KEY_UP = Spring::new(0.18, 0.0)`; `LEGEND_OUT = Spring::new(0.1, 0.0)` | `keycaps.rs:126-129` | Face travel/return |
| Well / tray | Dark well: top `bg_deep`, bottom `bg_base.mix(layer_01, 0.7)`, lip top `dark_a(0.5)`, lip bottom `light(0.09)`, depth `0.6`; light: top `layer_04.mix(layer_03,0.35)`, bottom `layer_03.mix(layer_02,0.75)`, lips `dark_a(0.11)`/`light(0.95)`, depth `0.14`; border width `max(hair,0.5)`; inset `y1 blur2.5`; tray padding `3.0`, gap `3.0` | `keycaps.rs:267-288` | Recessed tray |
| Entry/roll motion | Tray keys roll `Transition::push(Edge::Bottom)`; reduce motion `Transition::opacity()`; held arrivals `Transition::scale(0.96)` or opacity, springs `(KEY_UP, KEY_DOWN)`; chord tray motion `KEY_UP` | `keycaps.rs:131-135,313-323,352-359` | Chord changes |

### Behaviour & states
- Outer key holds fixed `height`; pressed key only increases top padding by `travel = skirt − rim`, shrinking bottom skirt padding so bounds never shift (`keycaps.rs:215-216,246,256-262`).
- Down/up uses `KEY_DOWN`/`KEY_UP`; Reduce Motion returns `Spring::NONE` (`keycaps.rs:133-135,261`).
- Legends are `a11y_hidden`; each key carries text label; chord text concatenates single-glyph legends (`⇧⌘K`) or joins words with `+` (`Ctrl+Shift+K`) (`keycaps.rs:201-203,218,258`).
- `legend_nudge`: only `⌃` offsets `0.16 × legend_px` downward (`keycaps.rs:108-114`).
- Rolling legend uses clip-rounded face and `(KEY_UP, LEGEND_OUT)`; reduced motion fades (`keycaps.rs:219-221,235-237,357-360`).
- Placeholder: tray height, px `8.0`, `row_title`, `faint` ink. Empty tray: tray height, px `10.0`, tray radius, 1.0 dashed border `3.0/2.5`, outline `light(0.20)` dark/`dark_a(0.20)` light, `description`, `muted` ink (`keycaps.rs:326-350`).

### How to reproduce
- Build each key as fixed-height outer box (`22/28`), padding top `travel` when down; inner cap column with x/top rim `0.5`, bottom padding `skirt − travel`.
- Cap radius `face_radius+0.5`, continuous; paint bottom fill plus top→bottom cap gradient; border `0.5` top→bottom rim; add `0.5` contact shadow and two cast shadow layers that cross-fade by `pressed`.
- Inside, face height `height − rim − skirt`, min-width `height − 2×rim`, x padding `6/8`, radius `4/5`, vertical gradient flipped by pressed state, centered 400-weight legend `11/13`, lh `14/16`.
- Sink face on click via `Spring(0.08, 0.0)`; return via `Spring(0.18, 0.0)`; disable both under Reduce Motion.
- Draw tray as a clipped rounded well radius `cap_radius + 3` = `7.5/8.5`, 3pt padding, 3pt gap, height `height+6` = `28/34`, dark `bg_deep → bg_base↔layer_01` gradient, `dark_a(0.5)`/`light(0.09)` lips and inset `0 1 2.5` depth 60%.
- Use exact dark material mixes above; do not use plain grey caps.
- Roll new chord legends from bottom edge (fade under Reduce Motion); scale arriving held keys from `0.96`.

## Callout card (`callout.rs`)
### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| Padding / gaps | `PY = 12.0`; horizontal `m.row_px` (`16.0`/`14.0`/`20.0`); icon-to-copy gap `m.icon_lead − m.icon` = `12.0`/`10.0`/`14.0`; copy gap `COPY_GAP = 3.0` | `callout.rs:14-17,113-116`, `theme/profiles.rs:10,17-18,33,40-41,56,63-64` | Spacing |
| Radius | `m.radii.lg`: `8.0` Utility, `10.0` Vault/Workspace, continuous corners | `callout.rs:117-118`, `theme/profiles.rs:26,49,72` | Card corner |
| Tone fill/rim/ink | `state.bg`, `callout_rim(state.border)`, `state.fg`; semantic dark rim lifts border `0.12` white/settles `0.10` black; light `0.30`/`0.06` | `callout.rs:77-80`, `surface.rs:231-235` | Semantic notes |
| Neutral/Muted fill/rim/ink | `layer_01`, `SurfaceLevel::Card.rim(p)`, `icon_muted` | `callout.rs:79` | Quiet notes |
| Border | `border_gradient(RIM=0.5, top, bottom)` | `callout.rs:121`, `surface.rs:127` | Top-lit hairline |
| Title | `row_title` + weight `500.0`; base `13.0 / lh 20.0 / tracking −0.04`; ink `p.text()`; wraps full width | `callout.rs:11,88,103`, `themes/opencode/src/lib.rs:218` | Title copy |
| Description | `description()` = `12.0 / 440 / lh 16.0 / tracking 0.0`, weight `400.0`; ink `p.muted()`; wraps full width | `callout.rs:13,89,104-106`, `theme.rs:337,415-416` | Body copy |
| Icon box/glyph | Box `m.icon × title_style.line_height` (`16×20`), centered; `icon(m.icon)` colored `ink` | `callout.rs:91-96`, `theme/profiles.rs:17,40,63` | Leading glyph |
| Default glyphs | Success `CIRCLE_CHECK`; Warning `WARNING`; Danger `CIRCLE_X`; Accent/Muted/Neutral `INFO` | `callout.rs:82-87` | Tone icons |
| Role | Default `"note"`; `"status"` for polite live announcements | `callout.rs:36,67-71` | A11y role |
| Layout | `w_full`, `items_start`, column copy `grow(1)`, `shrink()`, `min_w(0)` | `callout.rs:97-112` | Responsive layout |

### Behaviour & states
- Tone is visual-only: semantic fills/rim/inks come from calibrated status palette; semantic `state.bg = mix_srgb(card, signal, 0.08)`, `state.border = mix_srgb(card, signal, 0.20)`, `state.fg = role ink`, `state.icon = role signal` (`color.rs:21-23,63-69`).
- `Accent` resolves to Info; Muted/Neutral use `layer_01` and card rim (`callout.rs:34,77-80`, `theme.rs:490-498`).
- Icon is decorative (`a11y_hidden`); callout itself carries role and accessible label equal to title (`callout.rs:96,109-110`).
- No hover/pressed/disabled states; static informational surface (`callout.rs:74-123`).
- Custom `icon()` replaces only the glyph; outline family and sizing stay identical (`callout.rs:61-65,81-87`).

### How to reproduce
- Draw full-width card with continuous radius `lg` (`8/10/10`) and vertical padding 12; horizontal padding `row_px` (16/14/20).
- Set row alignment to top, not center; icon box is `16×20` (width `m.icon`, height title line-height 20), centered glyph, hidden from accessibility.
- Use gap `icon_lead − icon` = `12/10/14` between icon and copy column; copy column gap `3.0`, grow/shrink with `min-width: 0`.
- Render title at 13pt weight 500, lh20, tracking −0.04, `text_base`; description optional at 12pt weight 400, lh16, tracking 0, `text_muted`; both wrap to full width.
- Fill with semantic tone background, 0.5 gradient rim from `callout_rim(border)`, ink `state.fg`; fallback fill `layer_01`, card rim, `icon_muted`.
- Use INFO/CIRCLE_CHECK/WARNING/CIRCLE_X defaults for Info-like/Success/Warning/Danger contexts; allow explicit override.
- Expose title as accessible label and `role="note"` by default (`role="status"` when live).
