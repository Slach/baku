## Button variants, sizes & states

### Exact tokens
| token/name | exact value | file:line | used for |
|---|---|---|---|
| `ButtonTone` | `Neutral` (default), `Primary`, `Ghost`, `GhostMuted`, `Danger` | button.rs:52-64 | variants |
| `ButtonSize` | `Regular` (default), `Small` | button.rs:210-216 | sizes |
| Regular height | `28.0` (kit `ControlSize::Large.height`) | button_tests.rs:178, button.rs:225 | height |
| Small height | `24.0` (kit `ControlSize::Regular.height`) | button_tests.rs:179, button.rs:226 | height |
| padding_x | Regular `12.0`, Small `8.0` | button.rs:231-236 | horizontal pad |
| `ICON_GAP` | `6.0` | button.rs:48 | row gap |
| radius | Regular `p.m.radii.md`, Small `p.m.radii.sm`; Utility = `6.0 / 4.0`, Vault = `7.0 / 5.0`, Workspace = `7.0 / 5.0` | button.rs:239-244; theme/profiles.rs:26,49,72 | corner (continuous) |
| glyph/icon size | Regular `16.0`, Small `14.0` | button.rs:246-251 | icon |
| label font | `p.strong()` = 13/530/20 tracking `UI_TRACKING`; `GhostMuted` uses `p.row_title()` = 13/440/20 | button.rs:450; theme.rs:404-412 | label/rolling text |
| `PRIMARY_FILL` dark/light | `0xe4e4e7` / `0x1a1a1c` | button.rs:43 | Primary fill |
| `PRIMARY_INK` dark/light | `0x111111` / `0xffffff` | button.rs:44 | Primary ink+icon |
| Primary dark rest/hover/pressed | `#e4e4e7` / `#efefef` / `#d6d6da` | button.rs:76-78; tests:87 | fill |
| Primary dark rim | top `white.alpha(0.25)`, bottom `black.alpha(0.08)` | button.rs:79 | border |
| Primary dark contact/glint | `black.alpha(0.36)`; glint none | button.rs:80-81 | shadow |
| Primary light rest/hover/pressed | `#1a1a1c` / `#2c2c30` / `#111113` | button.rs:87-89; tests:88 | fill |
| Primary light rim | top `white.alpha(0.22)`, bottom `black.alpha(0.30)` | button.rs:90 | border |
| Primary light glint/contact | `white.alpha(0.14)`; `black.alpha(0.16)` | button.rs:91-92 | catch-light/shadow |
| Neutral dark rest/hover/pressed | `#262628` / `#2f2f32` / `#212123` | button.rs:98-100; tests:89 | fill |
| Neutral dark rim/contact | top `white.alpha(0.14)`, bottom `white.alpha(0.07)`; `black.alpha(0.32)` | button.rs:101-103 | border/shadow |
| Neutral light rest/hover/pressed | `#ffffff` / `#f6f6f7` / `#eeeeee` | button.rs:109-111; tests:90 | fill |
| Neutral light rim/contact | top `black.alpha(0.08)`, bottom `black.alpha(0.15)`; `black.alpha(0.06)` | button.rs:112-114 | border/shadow |
| Neutral ink/icon | `c.text_base` / `c.icon_base` | button.rs:104-105 | label |
| `DANGER_WASH` | `(0.12, 0.18, 0.22)` rest/hover/pressed | button.rs:160; tests:115-126 | danger fill alpha over ground |
| `DANGER_LIFT` | `0.25` toward white (dark ink only) | button.rs:127,162 | danger ink |
| `DANGER_RIM` | `(strong 0.30, quiet 0.18)`; dark top=strong, light top=quiet | button.rs:123-124,165 | danger border |
| danger signal | dark `srgb(0xfc9382)`, light `srgb(0xeb5a46)` | color.rs:89 (Role danger) | wash+rim |
| Ghost/GhostMuted fill | `Color::TRANSPARENT`, rim/glint/contact `None` | button.rs:141-148 | rest |
| Ghost hover/pressed | `c.hover` / `c.pressed` (kit tokens) | button.rs:144-145 | overlays |
| Ghost ink; GhostMuted ink | `c.text_base`; `c.text_muted` | button.rs:149 | rest ink |
| Ghost icon; GhostMuted icon | `c.icon_base`; `c.icon_muted` | button.rs:150 | rest icon |
| GhostMuted `lit` | `Some(c.text_base)` | button.rs:152 | hover/focus/press ink brighten |
| `DISABLED_ALPHA` | `0.45` (`layer_opacity`) | button.rs:46,502 | disabled |
| rim width `RIM` | `0.5` (`border_gradient`) | surface.rs:127; button.rs:261 | half-point top-lit rim |
| contact shadow | `Shadow { y: 1.0, blur: 2.0 }` | button.rs:264 | shadow |
| glint | `Shadow { y: 0.5, inset: true }` | button.rs:267 | catch-light |
| focus ring | `focus_ring(2.0, 0.0, p.k.c.border_focus)`; dark `srgb(0x8fb9f7)`, light `srgb(0x3673cb)` | button.rs:505; color.rs:133,135 | keyboard focus |
| `PRESS_SCALE` | `0.97` | motion.rs:52 | press sink |
| `POP_PRESS` | `SpringPair(Spring(0.14, 0.0), Spring(0.22, 0.0))` | motion.rs:56 | down 0.14s, release 0.22s |
| hover motion | enter `Anim::INSTANT`, leave `Curve::tween(0.10, Easing::EASE_OUT)` | theme.rs:317 | hover in/out |
| `RollingText::SPRING` | rolling label + width (`width_leads`); skipped under Reduce Motion | button.rs:491 | label change |

### Behaviour & states
- Every button is `row().h(height).px(padding_x).gap(6.0).center().role("button")`, continuous-corner squircle, rim inset via `border_gradient(RIM, top, bottom)`; disabled button: `.disabled(true).layer_opacity(0.45)`, not focusable, ignores pointer (tests:241,247-248).
- Hover layers `m.hover` over `m.fill`; pressed replaces hover with `m.pressed` (`interactive_with`, button.rs:201-204,269). Hover starts instantly, fades out on 0.10s ease-out (theme.rs:317).
- Press adds `press_scale(0.97)` and `press_motion(POP_PRESS.enter, POP_PRESS.exit)`; omitted under Reduce Motion (motion.rs:68-74). Layout/hit size unchanged.
- Focus ring only from keyboard (`keyboard_focus_only()`, `focusable(true)` by default); disabled overrides focusable; `.focusable(false)` keeps button pressable (tests:367-375).
- GhostMuted label/icon brighten to `c.text_base` on hover/focus/press via `group_color` and `press_color` (button.rs:475-478,496-498). Focus does not change fill, only ring.
- Primary dark: hover lifts toward white, press settles darker; light Primary: `#1a1a1c`→`#2c2c30` (hover lighter), press `#111113` darker. Light Neutral paper darkens hover→press (`#fff`→`#f6f6f7`→`#eeeeee`).
- Disabled: no hover/press overlays (`live = !disabled`), no `lit`, opacity 0.45.
- Danger ink dark = `mix_srgb(danger.fg, white, 0.25)`; light = `danger.fg`; contact shadow none.
- Tooltip: `help` + two spaces + formatted shortcut, else label + two spaces + shortcut, else help, else shortcut; description = non-blank help; shortcut_hint attached (button.rs:293-303,461-469; tests:378-398).
- Rolling label: `RollingText::new(key,label).font(font).color(m.ink).reduced_motion(...)`; edges follow width on `RollingText::SPRING` unless reduced motion (button.rs:482-493).
- `min_width` sets `.min_w`; label centres.

### How to reproduce
- Draw buttons as filled continuous-corner squircles, not rounded-rect outlines; apply the 0.5pt top-lit rim as an inset gradient (top colour, bottom colour), never an outer ring.
- Build 5 tones × 2 sizes using the exact fill/hover/press/rim/glint/contact/ink/icon values above for dark/light.
- Use height 28/24, side padding 12/8, gap 6, glyph 16/14, radius 6/4 (Utility) with icon+label centred.
- Font: 13px weight 530 line-height 20 for all tones except GhostMuted (13px weight 440 line-height 20); keep tracking token `UI_TRACKING`.
- Hover: instant in, 100ms ease-out out, overlay `hover` colour. Press: swap to `pressed`, add 0.97 scale on 0.14s critically damped spring, release 0.22s.
- Keyboard focus: 2pt ring (`border_focus`, dark `#8fb9f7` / light `#3673cb`) with 0 offset, only on keyboard focus.
- Disabled: 0.45 layer opacity, no pointer/focus/press; no rim change.
- Ghost/GhostMuted: transparent rest with no rim/shadow; hover/pressed use `c.hover`/`c.pressed`; GhostMuted ink brightens to body ink on hover/focus/press.
- Danger: composite `danger.icon` at 12/18/22% over the ground; rim at 30%/18% alpha with strong edge on top in dark (bottom in light); dark ink lifted 25% toward white.
- Respect Reduce Motion: no press scale and no rolling-width spring.
