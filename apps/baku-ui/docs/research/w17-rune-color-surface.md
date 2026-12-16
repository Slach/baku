## Colour math, surface constructors & elevation (Rune)

### Exact tokens

| token/name | exact value | file:line | used for |
|---|---|---|---|
| `WASH` | `0.08` | color.rs:21 | status tint over card |
| `RIM` (status rim) | `0.20` | color.rs:23 | callout/badge hairline tint |
| `RIM` (surface rim width) | `0.5` pt | surface.rs:127 | hairline border of every surface |
| `srgb()` decode | `v <= 0.04045 ? v/12.92 : ((v+0.055)/1.055)^2.4` | color.rs:33 | sRGB hex → linear |
| `encode()` | `v <= 0.003_130_8 ? v*12.92 : 1.055*v^(1/2.4)-0.055`, clamped 0..1 | color.rs:38 | linear → sRGB |
| `mix_srgb(a,b,t)` | interpolates gamma-encoded channels, alpha reset 1.0 | color.rs:43-46 | tint/wash compositing |
| `panel_ring(dark)` | dark `WHITE α 0x29/255`, light `BLACK α 0x14/255` | color.rs:141 | 0.5 pt panel ring |
| `panel_shadow(dark)` | `BLACK α 0x4d/255` dark, `0x14/255` light | color.rs:146 | panel drop shadow |
| Status dark inks/signals | success `0x8de8b8`/`0x46c97f`; warning `0xfcbe54`/`0xf0b429`; danger `0xfc9382`/`0xeb5a46`; info `0x8cb8ff`/`0x5b8def` | color.rs:87-90 | status role ink, dot signal |
| Status light inks/signals | success `0x1d6746`/`0x04a341`; warning `0x7c4b02`/`0xc27c08`; danger `0x7f1f29`/`0xd0121c`; info `0x2558b8`/`0x086feb` | color.rs:98-101 | light appearance |
| Accent dark | fill `0x5181c7`, focus `0x8fb9f7`, ink=info.ink | color.rs:133 | switch track, focus ring |
| Accent light | fill `0x366dbe`, focus `0x3673cb` | color.rs:135 | light |
| Card fill | dark `#1b1b1d`, light `#f7f7f8` | surface.rs:63-64 | capsule card |
| Panel fill | `p.k.c.bg_base` | surface.rs:65 | page |
| Floating glass fill | dark `#1c1c1e` α 0.95, light `WHITE` α 0.93 | surface.rs:59,61,132 | popovers; blur 18.0 pt (surface.rs:75) |
| Overlay glass fill | dark `#1d1d1f` α 0.98, light `WHITE` α 0.97 | surface.rs:60,62,133 | modal/⌘K; blur 14.0 pt (surface.rs:76) |
| Panel rim (top,bottom) | dark `(0.11,0.08)`, light `(0.07,0.10)` | surface.rs:93,100 | white/black alpha over ground |
| Card rim | dark `(0.075,0.065)`, light `(0.08,0.08)` | surface.rs:94,101 | whisper rim |
| Floating rim | dark `(0.14,0.09)`, light `(0.07,0.12)` | surface.rs:95,102 | |
| Overlay rim | dark `(0.15,0.10)`, light `(0.08,0.13)` | surface.rs:96,103 | |
| Panel drops `(y,blur,α)` | dark `(2,4,0.30),(1,2,0.30)`; light `(2,4,0.04),(1,2,0.06)` | surface.rs:115,119 | black shadows |
| Card drops | `[]` (none) | surface.rs:116 | |
| Floating drops | dark `(12,28,0.48),(4,10,0.36),(1,2,0.42)`; light `(12,28,0.12),(4,10,0.08),(1,2,0.06)` | surface.rs:117,120 | |
| Overlay drops | dark `(24,60,0.56),(8,20,0.38),(1,2,0.42)`; light `(24,60,0.14),(8,20,0.10),(1,2,0.06)` | surface.rs:118,121 | |
| `SCROLL_RULE` | `(2.0, 18.0)` pt linear ramp | surface.rs:137,143 | header hairline fade |
| `control_rim` | dark `(0.12,0.06)`, light `(0.09,0.17)` | surface.rs:193 | field/picker rim |
| `control_fill(active)` | dark rest `WHITE α 0.04`, active `WHITE α 0.07`; light rest `bg_base`, active `hover` over `bg_base` | surface.rs:204-207 | |
| `control_contact` | `BLACK α 0.28` dark, `0.05` light | surface.rs:213 | 1 pt contact shadow via `.shadow(1.0, 2.0, …)` (surface.rs:226) |
| `callout_rim` lift/settle | dark `(0.12,0.10)`, light `(0.30,0.06)` mix toward white/black | surface.rs:233-234 | tinted callout rim |
| `mini_caps` | inset `floor(h*0.25)`; font 10.5 when `h<20.0`, line_height 12.0; gap 2.0/3.0; radius=inset; rim `Shadow{spread:0.5, inset}`; fill `tint(0.07,0.045)`, rim tint `(0.05,0.06)` | surface.rs:249-268 | shortcut caps |
| Radii Utility profile | `xs 2, sm 4, md 6, lg 8, xl 10` | theme/profiles.rs:26 | `apply` takes `radii.lg` for cards (theme.rs:525) |
| `DISABLED_ALPHA` | `0.45` layer opacity | button.rs:46,502 | disabled buttons |
| `DANGER_WASH` | `(0.12, 0.18, 0.22)` rest/hover/pressed | button.rs:160 | danger signal alpha |
| `DANGER_LIFT` / `DANGER_RIM` | `0.25`; `(0.30, 0.18)` | button.rs:162,165 | danger ink/rim |
| Primary fill/ink | `(0xe4e4e7, 0x1a1a1c)` / `(0x111111, 0xffffff)` | button.rs:43-44 | |
| Hover/pressed derivations | `wash_step(from,to)=((to-from)/(1-from)).clamp(0,1)`; neutral dark `0x262628→0x2f2f32→0x212123`; neutral light `#ffffff→0xf6f6f7→0xeeeeee`; primary dark `→0xefefef→0xd6d6da`; primary light `→0x2c2c30→0x111113` | button.rs:168-169,76-111 | hover/pressed overlays |
| `POP_PRESS` / `PRESS_SCALE` | spring `(0.14,0)` enter, `(0.22,0)` exit; scale `0.97` | motion.rs:52,56 | tactile press |
| Hover motion | `Anim::INSTANT` enter, `Curve::tween(0.10, Easing::EASE_OUT)` leave | theme.rs:317 | disclosure hover |

### Behaviour & states
- `Role::over(card)` builds `{bg: mix(card,signal,0.08), border: mix(card,signal,0.20), fg: ink, icon: signal}` (color.rs:63-69).
- Rim is top-lit: every raised surface top > bottom brightness except Card, which may be flat `t>=b` (surface_tests.rs:35-38); top α ≤ 0.15 and top−bottom ≤ 0.051 in dark (surface_tests.rs:61-62); card rim both α ≤ 0.08 (surface_tests.rs:96).
- Card must lift from panel by OKLab ΔE 0.005..0.03 (surface_tests.rs:92); dark overlay ΔE 0.02..0.06 and is lightest ground (surface_tests.rs:111-114); `Overlay.fill(dark).alpha(1)` = `#1d1d1fff` (surface_tests.rs:115).
- Shadow reach `y+blur`: Card 0 < Floating 40 < Overlay 84 (surface_tests.rs:47-49; surface.rs:116-118).
- Glass only at Floating/Overlay, opacity 0.90..0.98, overlay denser than floating (surface_tests.rs:134-138); blur ranges 16..20 and 10..16 (surface_tests.rs:131-132). Body text WCAG ≥ 7.0, muted ≥ 4.5 over any backdrop (surface_tests.rs:154,159); bright shapes behind overlay ≤ ΔE 0.035 (surface_tests.rs:176).
- `control_fill(active)` lift < 0.06 OKLab L; light rest == `bg_base` (surface_tests.rs:278-281); dark active brighter, light active darker (surface_tests.rs:274-277); control rim ≤ floating rim + 0.021 α (surface_tests.rs:295).
- `scroll_rule_opacity`: 0 at ≤2 pt, linear to 1 at 18 pt, clamps, NaN→0 (surface.rs:143; surface_tests.rs:184-190).
- Blend-mode correctness: rims/shadows/controls authored for sRGB; in linear-light windows `rune::theme::for_blend` re-solves alpha so pixel difference ΔE < 0.01 (surface.rs:162-164; surface_tests.rs:339-395).
- Button states: hover/pressed are an overlay drawn over fill (`rune_kit::over(hover, rest)` / `over(pressed, rest)`), pressed replaces hover (button.rs:177-180,201-203); ghost muted ink brightens to `text_base` on hover/focus/press (`lit`, button.rs:152,195-197); disabled uses `layer_opacity(0.45)` (button.rs:502).
- Callout rims keep hue (ΔE < 0.12 from base, top lighter, bottom darker; surface_tests.rs:253-254).

### How to reproduce
1. Decode/encode with exact IEC sRGB thresholds (0.04045 / 0.003_130_8); blend authored alpha in sRGB space.
2. Draw every surface with `.radius(r).continuous_corners().fill(fill).border_gradient(0.5, top, bottom)` (surface.rs:174).
3. Compute rim = white (dark) or black (light) at per-level alpha over the opaque ground (glass pre-composited over `bg_base` via `mix_srgb`), then blend-mode-correct if window blends linearly.
4. Stack drop shadows farthest-first as black at listed α, offset-y `y`, blur `blur`; omit entirely for Card.
5. Apply `backdrop_blur(18)` for Floating and `14` for Overlay; skip under Reduce Transparency.
6. Use dark card `#1b1b1d` / light `#f7f7f8`, not `bg_base`, for cards.
7. Use the field mold (`control_field`): fill by active state, control rim, `.shadow(1.0, 2.0, contact)`.
8. Use mini-keycap padding = ⌊0.25·h⌋ for px and radius, 0.5 pt inset shadow rim.
9. Derive hover/pressed fills either as explicit hex targets or overlay α via `wash_step`; animate press with spring `(0.14,0)`/`(0.22,0)` and scale 0.97, hover out 0.10 s ease-out.
10. Hold contrast gates: OKLab ΔE card-to-panel 0.005–0.03, overlay-to-panel 0.02–0.06, glass text WCAG ≥7 body / ≥4.5 muted.
