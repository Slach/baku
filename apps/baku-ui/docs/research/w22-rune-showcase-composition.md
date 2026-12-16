## Rune app composition (Anomaly Rune / anomaly-rune-ui)

### Exact tokens

| token/name | exact value | file:line | used for |
|---|---|---|---|
| HEADER_H | `48.0` (traffic-light centre `8 + 48/2 = 32`) | theme.rs:173 | pane title bar, sidebar-header slot |
| PANEL_INSET | `8.0` | theme.rs:175 | content panel inset all sides; sidebar gap |
| PANEL_RADIUS | `10.0` (continuous) | theme.rs:177 | floating content panel |
| ISLAND_RADIUS | `12.0` | shell_style.rs:31 | FloatingSidebar island |
| ISLAND_PAD | `8.0` | shell_style.rs:33 | island content inset |
| FLUSH_END | `10.0` | shell_style.rs:37 | flush sidebar right inset |
| SIDEBAR_MIN / MAX | `180.0` / `380.0` | sidebar.rs:14-15 | drag range |
| UTILITY.sidebar_w / px | `220.0` / `8.0` | profiles.rs:20-21 | default sidebar width/inset, nav pill px |
| VAULT.sidebar_w / px | `208.0` / `6.0` | profiles.rs:43-44 | Vault |
| WORKSPACE.sidebar_w / px | `236.0` / `10.0` | profiles.rs:66-67 | Workspace |
| gutter | Utility `32.0`, Vault `28.0`, Workspace `40.0` | profiles.rs:7,30,53 | page text rail |
| section_gap / label_gap | `24.0`/`8.0`, `20.0`/`6.0`, `32.0`/`10.0` | profiles.rs:8-9,31-32,54-55 | between sections / label→card |
| row_px / row_py / row_gap | `16.0`/`8.0`/`24.0`; `14.0`/`6.0`/`20.0`; `20.0`/`10.0`/`28.0` | profiles.rs:10-12,33-35,56-58 | row inset and copy→control gap |
| row_h / row_h_described / row_h_compact | `48.0`/`60.0`/`28.0`; `40.0`/`52.0`/`26.0`; `52.0`/`66.0`/`30.0` | profiles.rs:13-15,36-38,59-61 | row min-heights, nav pill height, segmented height |
| icon / icon_lead / dot | `16.0`/`28.0`/`8.0`; `16.0`/`26.0`/`7.0`; `16.0`/`30.0`/`8.0` | profiles.rs:17-18,19; 40-42;63-65 | glyph size, icon column, status dot |
| radii xs/sm/md/lg/xl | `2/4/6/8/10`; `2/5/7/10/14`; `2/5/7/10/12` | profiles.rs:26,49,72 | chips/buttons/fields/cards/modals |
| nav_gap / segment_px | `4.0`/`8.0`; `2.0`/`8.0`; `4.0`/`12.0` | profiles.rs:22-23,45-46,68-69 | between nav items / segment padding |
| content_max | `720.0` / `640.0` / `780.0` | profiles.rs:24,47,70 | card column cap |
| RIM | `0.5` | surface.rs:127 | half-point rim / hairline |
| WINDOW size / min | `(980.0, 680.0)` / `(520.0, 480.0)` | theme.rs:188 | window |
| breakpoints | compact nav `< 800.0`, stacked rows `< 520.0` | layout.rs:14-15 | responsive |
| Chrome | `full_size_content: true`, `traffic_lights: Some((25.0, 25.0))` | main.rs:207 | titlebar/traffic lights |
| sidebar fills | Flush `#0e0e10` dark / `#f7f7f8` light; Island `#1b1b1d` / `#f3f3f5` | shell_style.rs:100-101 | sidebar ground |
| card fill | `#1b1b1d` dark / `#f7f7f8` light | surface.rs:63-64 | SettingsCard |
| floating / overlay fill | `#1c1c1e` α`0.95`/`0.93`; `#1d1d1f` α`0.98`/`0.97` | surface.rs:59-62,132-133 | glass; blur `18.0`/`14.0` (surface.rs:75-76) |
| accent | fill `#5181c7` / `#366dbe`, focus `#8fb9f7` / `#3673cb` | color.rs:133-135 | accent tracks, focus rings |
| status inks (dark) | success `#8de8b8`, warning `#fcbe54`, danger `#fc9382`, info `#8cb8ff` | color.rs:87-90 | text/icons (signals `#46c97f`,`#f0b429`,`#eb5a46`,`#5b8def`) |
| panel ring | white α`0x29/255`, black α`0x14/255` | color.rs:141 | panel 0.5pt ring |
| card divider | black/white α`0.06`, hairline | settings.rs:326,330 | between rows |
| SIDEBAR_SPRING / DISCLOSURE_SPRING | `Spring::new(0.3, 0.0)` / `Spring::new(0.26, 0.0)` | sidebar.rs:17; controls.rs:18 | sidebar glide / disclosure fold |
| SWIFT / SNAP / SETTLE | `(0.22,0.0)/(0.15,0.0)`; `(0.22,0)/(0.16,0)`; `(0.30,0)/(0.24,0)` | motion.rs:25,27,31 | overlays / popovers / large travel |
| PRESS_SCALE / POP_PRESS | `0.97`; `(0.14,0)/(0.22,0)` | motion.rs:52,56 | tactile press |

Typography (`Paint` methods, theme.rs:334-438; kit text styles from Rune OpenCode):

| role | size/weight/line-height/tracking | ref |
|---|---|---|
| title (pane/modal) | `14/500/21`, tracking `-0.10` | theme.rs:398-401 |
| label / section heading | `13/530/16`, tracking `-0.04` | theme.rs:402-405,343 |
| row_title (nav, rows) | `13/440/20`, tracking `-0.04` | theme.rs:406-409 |
| strong (buttons, selected nav) | `13/530/20`, tracking `-0.04` | theme.rs:410-413 |
| description | `12/440/16`, tracking `0.0` | theme.rs:337,414-416 |
| meta (captions, foot) | `11/440/12`, tracking `+0.04` | theme.rs:418-421,344 |
| tag (nav group, chips) | `11/530/12`, tracking `+0.04` | theme.rs:422-425 |
| display | `18/600/24`, tracking `-0.22` | theme.rs:339 |
| headline | `22/600/28`, tracking `-0.35` | theme.rs:341 |
| mono | p.k.ty.mono | theme.rs:432-434 |

Section labels are NOT uppercase: plain title-case text at `13/530/16`, tracking `-0.04`, colour `p.muted()` (theme.rs:513-520); nav groups use `tag()` `11/530/12` +`0.04`, colour `p.faint()`, `pt(10)/pb(4)` (nav.rs:153-161). Foot labels use `p.tag()` (chrome.rs:188).

### Behaviour & states

- Click never lights a focus ring; Tab does (`cx.keyboard_focus_only()`, chrome.rs:17); interactives set `.keyboard_focus_only()` and `focus_ring(2.0, -2.0, c.border_focus)` (settings.rs:310; controls.rs:224; nav.rs:141 uses inset `-(half+2)`).
- Nav selection/hover lands next frame (`Transition::none()`, `Anim::INSTANT`, `motion(Spring::NONE)`), nav.rs:122-126. Hover wash `c.hover` full-hit-area overlay (nav.rs:94-102). Selected: fill per style (`pressed` / wash `0.075,0.06` / `0.085,0.07`), shell_style.rs:188-207; icon `icon_muted`→`icon_base` (or `icon_accent` in island, nav.rs:73-77); title `text_muted`→`text_base`, strong weight only in FlushHairline (nav.rs:78-82).
- Sidebar toggle: `TOGGLE 28.0`, glyph `20.0`, radius `radii.md`, hover/press instant, glyph cross-fade on SIDEBAR_SPRING; resize handle hit `8.0`, pill `4×40` radius `2`, enter `0.15s cubic(0.2,0.8,0.2,1.0)` delayed `0.2`, exit `0.11s cubic(0.4,0,1,1)` (sidebar.rs:28-38,144-145,163-164).
- Dragged sidebar clamps per style; Escape-cancelled drag restores width; closed contents fade to `FADE_FLOOR 0.5` on SIDEBAR_SPRING (sidebar.rs:23,87-99; shell.rs:266).
- Shell swaps and density changes use `tx.instant()` (chrome.rs:162; appearance.rs:33); pane swaps `Transition::none()` (settings.rs:451; shell.rs:406).
- Disabled row: title→muted, icon→`icon_faint`, switch `State::Disabled`, no pointer/focus (settings.rs:184,221,305-306).
- Row highlight (search hit): fill `bg_accent.alpha(0.12)` (settings.rs:291). Row press uses `p.k.interactive` + focus ring; switch rows are inert outside the switch (settings.rs:294-312).
- Disclosure: caret `14.0` `icon_muted` rotates `0`→`FRAC_PI_2` on DISCLOSURE_SPRING; rows fade in on spring, close fades only last `0.05`; bottom feather `12.0`; reduced motion = opacity fade `REDUCED` (controls.rs:200-205,256-265; motion.rs:38).
- Header hairline fades in with scroll: opacity 0→1 across scroll `2.0..18.0` (surface.rs:137-143); body fades top `20.0`/bottom `28.0` (shell.rs:24).
- Segmented: height `row_h_compact`, inset `2.0`, pill radius `radii.md - 2.0`, selected weight `strong().weight`, disabled dim `0.45` (segmented.rs:44,54,336-338,419-420).
- Nav group hidden in compact bar (nav.rs:148-151).

### How to reproduce

- Compose window as `SettingsShell`: left sidebar slot + content panel; `Chrome{full_size_content:true, traffic_lights:Some((25,25))}`; titlebar 48pt with title/actions on text rail (`content_max + 2*card_edge`, pl `gutter`, pr `card_edge`, gap `8`) and scroll-driven hairline (shell.rs:339-381).
- Support three shells with identical behaviour: FloatingPanel (recessed ground `bg_deep`, floating panel inset 8, radius 10), FlushHairline (full-bleed, sidebar fill, 0.5pt seam), FloatingSidebar (island inset 8, pad 8, radius 12, two-layer drop shadow) (shell_style.rs:90-103,214-242).
- Sidebar: default width per density profile, inset per shell, head (app mark `24.0` + name strong + tagline meta, pb 10, gap 10, chrome.rs:58-71), search field, nav list, spacer, foot (rule + label + Appearance/Density switches + version) (chrome.rs:185-215).
- Use density profiles as the single spacing source: rows `min_h row_h|row_h_described`, `px row_px`, `py row_py` (or `+2` stacked), gaps `8.0`/`row_gap`, leading icon column `icon_lead` with glyph `icon`; cards edge `gutter - row_px` (theme.rs:147-151; settings.rs:264-288).
- Build page as column gap `section_gap`, each section label (`h 16.0`, `mx row_px`, gap 8) then `label_gap` then card (radius `radii.lg`, continuous corners, 0.5pt top-lit gradient rim, full-bleed rows with rounded first/last corners) (settings.rs:354-366,420-441).
- Section micro-label = `p.label()` mixed-case `13/530/16` `-0.04` muted; nav group = `p.tag()` `11/530/12` `+0.04` faint, pt 10/pb 4.
- Icons: `rune_theme_opencode::icons` (Lucide-style constants: SETTINGS_GEAR, APPEARANCE, SHIELD, LAYOUT_RIGHT, INFO, ENTER, MONITOR, etc., state.rs:52-59, general.rs:51; `rune_kit::glyphs::KEYBOARD` modals.rs:38); sizes 16 rows/lead, nav 16 (14 in Hairline, shell_style.rs:199), chevrons 14–16, toggle 20; colours `icon_base`/`icon_muted`/`icon_faint`/`icon_accent`.
- Surfaces: one overhead light — rim alphas dark Panel `(0.11,0.08)`, Card `(0.075,0.065)`, Floating `(0.14,0.09)`, Overlay `(0.15,0.10)`; drops Panel `(2,4,0.30),(1,2,0.30)`, Card none, Floating 3 drops, Overlay 3 (surface.rs:91-122).
- Motion: critically damped springs, instant hover enter + `0.10s EASE_OUT` leave, presses `0.97` on POP_PRESS, selection pill LEAD `0.11`/TRAIL `0.28`; respect Reduce Motion as opacity-only `0.15s` (theme.rs:314-318; motion.rs:25-63).
- Glass fields (search/picker) use `surface::control_field`: dark white α`0.04`/active `0.07`, light `bg_base`, radius `radii.md`, top-lit rim `(0.12,0.06)` dark, 1pt contact shadow (surface.rs:187-220). Search bar height `row_h_compact + 2.0` (settings_search.rs:374).
