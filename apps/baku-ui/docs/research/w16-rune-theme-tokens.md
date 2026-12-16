## Dark theme colour tokens: Anomaly Rune

Source legend: `theme.rs`, `profiles.rs`, `color.rs`, `surface.rs`, `theme_tests.rs` = `crates/anomaly-rune-ui/src/...`; `oc-theme.json` = `rune-theme-opencode@aa57d4b:themes/opencode/assets/theme.json`; `oc-lib.rs` = same revision `themes/opencode/src/lib.rs`. The dependency revision is pinned at `Cargo.toml:18`, and `theme.rs:279` clones its kit.

### Exact tokens

| token/name | exact value | file:line | used for |
|---|---|---|---|
| Window / page ground (`bg_deep`) | `#080808ff` | `oc-theme.json:2193`, mapped `oc-lib.rs:200`, asserted `theme_tests.rs:191` | window behind panels |
| Panel ground (`bg_base`) | `#161616ff` | `oc-theme.json:2189`, `oc-lib.rs:199`, `theme_tests.rs:191` | content panel; base for status washes |
| Kit `page` token | `#121212ff` | `oc-theme.json:1339`, `oc-lib.rs:198` | palette page field |
| Layers 01–04 | `#242424ff`, `#2e2e2eff`, `#3a3a3aff`, `#5c5c5cff` | `oc-theme.json:2196-2199`, mapped `oc-lib.rs:201-204` | nested layers, selected list rows |
| Inverse / contrast | `#ffffffff` / `#5c5c5cff` | `oc-theme.json:2195`, `:2192`; `oc-lib.rs:205-206` | inverse and contrast surfaces |
| Neutral button / contrast icon button | `#ffffff0f` / `#dbdbdbff` | `oc-theme.json:2190`, `:2194`; `oc-lib.rs:207-208` | kit button fills |
| Legacy surfaces | `surface-base #1c1c1cff`, `surface-weak #282727ff`, `surface-raised-base #232323ff`, `surface-raised-base-hover #282828ff`, `surface-float-base #151515ff` | `oc-theme.json:2011,2066,2050,2052,2037`; mapped `oc-lib.rs:245-251` | legacy palette tokens |
| Rune Panel | `p.k.c.bg_base` = `#161616ff`; rim white α `0.11`→`0.08`; shadow `(2,4,.30),(1,2,.30)` | `surface.rs:65,93,115` | content panel beside sidebar |
| Rune Card | `#1b1b1dff`; rim white α `0.075`→`0.065`; no drop shadow | `surface.rs:63,94,116`, `surface_tests.rs:81` | cards of rows |
| Rune Floating | `srgb(0x1c1c1e).alpha(0.95)`; blur `18.0` pt; rim white α `0.14`→`0.09`; shadows `(12,28,.48),(4,10,.36),(1,2,.42)` | `surface.rs:59,75,95,117,132` | listboxes, popovers, results |
| Rune Overlay | `srgb(0x1d1d1f).alpha(0.98)`; blur `14.0` pt; rim white α `0.15`→`0.10`; shadows `(24,60,.56),(8,20,.38),(1,2,.42)` | `surface.rs:60,76,96,118,133`, `surface_tests.rs:115` | modals, command palette, toasts |
| Panel ring / shadow | `#ffffff29` / `#0000004d` | `color.rs:141,146`, `theme_tests.rs:193,195`; 0.5 pt ring `theme.rs:501-503` | content-panel chrome |
| Rims / control material | `RIM=0.5`; control rim white α `0.12`→`0.06`; fill white α `0.04` rest, `0.07` active; contact black α `0.28` over page | `surface.rs:127,193,204-205,213` | half-point top-lit edges, fields |
| Text primary (`text_base`) | `#fafafaff` | `oc-theme.json:2336`, `oc-lib.rs:214` | body/title ink |
| Text muted (`text_muted`) | `#aeaeaeff` | `oc-theme.json:2342`, `oc-lib.rs:215` | secondary copy |
| Text faint (`text_faint`) | `#808080ff` | `oc-theme.json:2340`, `oc-lib.rs:216` | tertiary/caption ink |
| Text inverse / contrast | `#161616ff` / `#ffffffff` | `oc-theme.json:2341,2339`; `oc-lib.rs:217-218` | ink on inverse/contrast fills |
| Text accent | `#8cb8ff` (info ink) | `color.rs:90,133`, `theme.rs:291` | accent words/line icons |
| Icon base / muted / faint | `#dbdbdbff` / `#808080ff` / `#5c5c5cff` | `oc-theme.json:2256,2260,2258`; `oc-lib.rs:220-222` | icons |
| Icon inverse / contrast | `#161616ff` / `#fafafaff` | `oc-theme.json:2259,2257`; `oc-lib.rs:223-224` | icons on inverse/contrast |
| Legacy inks | `text-strong #edededff`, `text-weak #707070ff`, `text-weaker #505050ff`, `text-invert-strong #ede8e4ff` | `oc-theme.json:2115,2117,2118,2094` | legacy kit text roles |
| Disabled | no v2 text-disabled token; buttons use `DISABLED_ALPHA=0.45`; legacy `border-disabled #444342ff`, `border-strong-disabled #3f3e3eff`, `border-weak-disabled #373635ff`, `icon-disabled #393938ff`, `icon-strong-disabled #4d4d4bff`, `input-disabled #1d1d1dff` | `button.rs:46`; `oc-theme.json:1401,1416,1428,1706,1733,1799` | disabled controls (whole-layer opacity) |
| Borders muted / base / strong | `#ffffff14` / `#ffffff1a` / `#ffffff33` | `oc-theme.json:2215,2212,2216`; `oc-lib.rs:226-228` | quiet/default/strong borders |
| Border inverse / legacy weak/hover/active | `#fafafaff`; `border-weak-base #282828ff`, `border-hover #565453ff`, `border-active #5f5d5cff` | `oc-theme.json:2214,1427,1403,1395`; `oc-lib.rs:253-255` | legacy field/control borders |
| Accent fill | `#5181c7` (`oklch(0.60 0.12 258)` dark) | `color.rs:120-121,133`, assigned `theme.rs:290` | on tracks, checkboxes, selected candidate wash/rim |
| Focus ring | `#8fb9f7` | `color.rs:133`, assigned `theme.rs:290`; base OpenCode `#a2bcff` replaced at `theme.rs:290` (`oc-theme.json:2213`) | keyboard focus ring |
| Accent ink | `#8cb8ff` | `color.rs:90,133`, `theme.rs:291` | accent copy, accent icons |
| Checkbox checked | fill/border = accent `#5181c7`; mark = `knob_on #eeeeee` | `theme.rs:295-297`; `oc-theme.json:2246`, `oc-lib.rs:240` | checked box |
| Success | ink `#8de8b8`, signal `#46c97f`; wash = signal α `0.08` over `#161616` (computed `#1d422b`), rim α `0.20` (computed `#25623e`) | `color.rs:87,21-23,63-66`, applied `theme.rs:282-284` | success state |
| Warning | ink `#fcbe54`, signal `#f0b429`; wash `0.08` (`#4e3b18`), rim `0.20` (`#76581b`) | `color.rs:88,21-23`, `theme.rs:285` | warning state |
| Danger | ink `#fc9382`, signal `#eb5a46`; wash `0.08` (`#4d211d`), rim `0.20` (`#732e25`) | `color.rs:89,21-23`, `theme.rs:286` | danger/critical state |
| Info | ink `#8cb8ff`, signal `#5b8def`; wash `0.08` (`#222f4e`), rim `0.20` (`#2e4575`) | `color.rs:90,21-23`, `theme.rs:287` | info state |
| Selection (Rune candidate) | accent α `0.16` wash over ground; rim accent α `0.50` top → `0.34` bottom; check `icon_accent #8cb8ff`; row px `10.0`, py `8.0`, gap `10.0`, radius `md` | `decision.rs:54-56,429,432,438-442` | selected candidate row |
| Selection (listbox) | `layer_03 #3a3a3aff`; otherwise `TRANSPARENT` | `settings_search.rs:433`; `oc-theme.json:2198` | selected option |
| Legacy selection tokens | `border-selected #1456f7e6`, `border-interactive-selected #1456f7ff`, `border-weak-selected #02175899`, `border-strong-selected #00207d99`, `border-weaker-selected #004bff29`, `input-selected #0643daff`, `icon-selected #ede8e4ff` | `oc-theme.json:1413,1412,1431,1419,1437,1802,1730` | legacy selection tokens |
| Hover / pressed / scrim overlays | hover `#ffffff0f`, pressed `#ffffff1a`, scrim `#00000099`; contrast hover `#0000003d`, contrast pressed `#00000066` | `oc-theme.json:2280-2282,2278-2279`; mapped `oc-lib.rs:230-234` | interaction washes |

#### Profiles

| profile | exact metrics | file:line |
|---|---|---|
| Utility (default) | gutter `32.0`, section_gap `24.0`, label_gap `8.0`, row_px `16.0`, row_py `8.0`, row_gap `24.0`, row_h `48.0`, row_h_described `60.0`, row_h_compact `28.0`, header_h `48.0`, icon `16.0`, icon_lead `28.0`, dot `8.0`, sidebar_w `220.0`, sidebar_px `8.0`, segment_px `8.0`, nav_gap `4.0`, content_max `720.0`, panel_inset `8.0`, radii `xs 2.0 / sm 4.0 / md 6.0 / lg 8.0 / xl 10.0` | `profiles.rs:6-27` |
| Vault | gutter `28.0`, section_gap `20.0`, label_gap `6.0`, row_px `14.0`, row_py `6.0`, row_gap `20.0`, row_h `40.0`, row_h_described `52.0`, row_h_compact `26.0`, header_h `48.0`, icon `16.0`, icon_lead `26.0`, dot `7.0`, sidebar_w `208.0`, sidebar_px `6.0`, segment_px `8.0`, nav_gap `2.0`, content_max `640.0`, panel_inset `8.0`, radii `2.0 / 5.0 / 7.0 / 10.0 / 14.0` | `profiles.rs:29-50` |
| Workspace | gutter `40.0`, section_gap `32.0`, label_gap `10.0`, row_px `20.0`, row_py `10.0`, row_gap `28.0`, row_h `52.0`, row_h_described `66.0`, row_h_compact `30.0`, header_h `48.0`, icon `16.0`, icon_lead `30.0`, dot `8.0`, sidebar_w `236.0`, sidebar_px `10.0`, segment_px `12.0`, nav_gap `4.0`, content_max `780.0`, panel_inset `8.0`, radii `2.0 / 5.0 / 7.0 / 10.0 / 12.0` | `profiles.rs:52-73` |

Colours are identical across all three profiles; the profile changes only radii, segment padding and large-button radius (`theme.rs:292,301,306`), verified at `theme_tests.rs:90-103`. Profiles also differ in density intent: Utility is the 48-point-row menu-bar utility, Vault the dense list/detail with the largest cards/modals, Workspace the roomy desktop window (`theme.rs:30-37`, `theme_tests.rs:72-79`).

### Behaviour & states

- **Hover/pressed:** hover overlays `#ffffff0f` and pressed overlays `#ffffff1a`; hover motion arrives `INSTANT` and leaves on `Curve::tween(0.10, Easing::EASE_OUT)`; press uses `POP_PRESS` enter/exit (`theme.rs:317-318`).
- **Focus:** keyboard-only 2 pt ring, 0 offset, `border_focus #8fb9f7` (`button.rs:505`; other call sites `decision.rs:370`, `modal.rs:403`, `palette/render.rs:122`). Tests require ≥3:1 on card, panel and window (`theme_tests.rs:316-319`).
- **Selected:** candidate rows take a 16% accent wash with a 50%→34% accent top-lit rim and accent check (`decision.rs:429,438-442`); listbox selection uses flat `layer_03` (`settings_search.rs:433`).
- **Disabled:** button becomes non-live, non-focusable, `disabled(true)`, `layer_opacity(0.45)` (`button.rs:473,501-505`).
- **Status marks:** `tone_mark` maps statuses to `signal`, accent to `info.icon #5b8def`, muted to `icon_faint #5c5c5c`, neutral to `icon_base #dbdbdb` (`theme.rs:476-485`); `state(Tone::Accent)` returns the info state (`theme.rs:490-498`).
- **Blend:** sRGB is the default; authored translucent alphas are re-solved over `bg_base` in linear-blend windows (`surface.rs:158-163`, `theme.rs:267-274`). Reduce Transparency skips glass blur, leaving the dense tint (`surface.rs:20-21`).
- **Contrast gates:** neutral inks clear WCAG + Stevens gates on card, panel and window; status washes must stay `ΔE 0.02..=0.07` and rims `> wash, ≤0.16` (`theme_tests.rs:208-249`).

### How to reproduce

- Build the neutral ladder exactly: window `#080808`, panel `#161616`, layers `#242424/#2e2e2e/#3a3a3a/#5c5c5c`; put cards at `#1b1b1d` with no shadow.
- Draw glass levels as dense tint + blur: Floating `#1c1c1e` at 95% with 18 pt blur, Overlay `#1d1d1f` at 98% with 14 pt blur.
- Give every surface a 0.5 pt top-lit gradient rim in white alpha using the level pairs above, over continuous corners; use the exact shadow ladders.
- Use `#fafafa/#aeaeae/#808080` for primary/muted/faint text; never introduce a disabled ink token—dim disabled controls to 45%.
- Override the base accent after loading neutrals: fill `#5181c7`, focus `#8fb9f7`, ink `#8cb8ff`; mirror fill on checked boxes with `#eeeeee` mark.
- Generate status colours as three materials—ink for words, signal for dots, and 8%/20% sRGB mixes of signal over the panel for wash/rim; never reuse one colour.
- Use white overlay `#ffffff0f`/`#ffffff1a` for hover/pressed; selected candidates use 16% accent wash and 50%→34% accent rim.
- Keep focus rings keyboard-only, 2 pt, zero offset, `#8fb9f7`; verify ≥3:1 on all grounds.
- Apply the profile table purely to geometry/radii; keep the dark palette unchanged across Utility, Vault and Workspace.
