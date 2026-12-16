## Dark pro-app legibility and colour judgement

1. **Grey-on-grey text fails basic legibility** (apps: DaVinci Resolve, Blender, macOS)
   - Evidence: A Resolve 18 user found "the user interface text is unreadable, It is very tiny, and the color is gray on gray" — https://forum.blackmagicdesign.com/viewtopic.php?f=21&t=159729
   - Agent-first verdict: KEEP — the director must read shot, take and revision IDs at a glance while scanning fast.
   - Rule for Baku: Every text token ≥4.5:1 on its actual surface; icons, borders and focus rings ≥3:1; metadata never relies on a faded grey below 4.5:1.

2. **Tiny 9–10 px labels and fixed scaling** (apps: Resolve, Premiere Pro, VS Code)
   - Evidence: Resolve 18.1 users said the "font a little bit smaller and it's making it hard to read" on a 4K display — https://forum.blackmagicdesign.com/viewtopic.php?f=21&t=170647
   - Agent-first verdict: KEEP — revision numbers, timecodes and take names are error-prone when micro-sized.
   - Rule for Baku: 11 px hard floor; 12 px for labels/chips, 14 px body, 20 px panel titles; test at 100/125/150% scaling on 1440×900.

3. **Saturated accents vibrate against dark chrome** (apps: iOS Coinbase, dark design systems)
   - Evidence: NN/g found a compliant 4.59:1 saturated blue still "seems to blur slightly with the dark background" — https://www.nngroup.com/articles/dark-mode-users-issues/
   - Agent-first verdict: KEEP — the program monitor and shot states must not compete with loud accents.
   - Rule for Baku: Desaturate accent tokens for dark surfaces; never set accent-coloured paragraph text; use accent as a 3 px edge/bar or filled badge with neutral text.

4. **Colour-only state coding excludes colour-blind users** (apps: Premiere Pro, Kdenlive, Resolve)
   - Evidence: A red/green colour-blind Premiere user "can't really see the differences between the yellow and green color in the render bar" — https://community.adobe.com/t5/premiere-pro-ideas/change-the-color-of-the-render-bar-in-timeline/idi-p/11879508
   - Agent-first verdict: KEEP — render, take and lint states are the console's core signals.
   - Rule for Baku: Every state carries a word plus shape/icon ("Rendering ◐", "✓ Approved", "✕ Failed"); no unlabelled dots; pass a greyscale screenshot test.

5. **Tinted UI biases colour judgement of footage** (apps: Resolve, Kdenlive, grading suites)
   - Evidence: Resolve's UI measured "approximately 40/40/46", which one colourist said can "contaminate how your brain interprets the color balance" — https://creativecow.net/forums/thread/resolve-ui-background-is-blue-biased/
   - Agent-first verdict: ADAPT — Baku is a review console, not a grading suite, but the program monitor still needs neutral surround.
   - Rule for Baku: All chrome (R=G=B) around and behind the program monitor; no saturated accent within 48 px of the viewer; verify with a screenshot eyedropper.

6. **Viewer surround distorts contrast and adaptation** (apps: Resolve, SMPTE reference rooms)
   - Evidence: SMPTE ST 2080-3 requires a neutral grey surround because it "prevents the eye from changing adaptation level" — https://pub.smpte.org/pub/st2080-3/st2080-3-2017.pdf
   - Agent-first verdict: ADAPT — skip bias-light/room calibration hardware; apply the neutral-surround principle to the on-screen monitor.
   - Rule for Baku: Program monitor sits in a fixed #1a1a1a–#202020 matte with a 1 px neutral outline; offer a mid-grey matte toggle; adjacent panels never brighter than the matte.

7. **Dark-only themes and harsh white-on-black text** (apps: Premiere Pro 25, Resolve, macOS)
   - Evidence: A Premiere 25 user called the new themes "still much darker than i'd like" and reported "struggling straining my eyes during long edit sessions" — https://community.adobe.com/feature-requests-730/colour-theme-missing-option-in-prem-25-1328097
   - Agent-first verdict: ADAPT — keep dark default, restore user control and avoid halation.
   - Rule for Baku: Default lifted charcoal #141416 with #E6E6E8 text; no #000/#FFF text pairs; ship Graphite and Mid-Dark themes plus an in-app High Contrast toggle.

8. **Low-contrast dimming and ignored OS contrast settings** (apps: Premiere Pro, Resolve, NN/g)
   - Evidence: NN/g warns low contrast can "risk sending users the wrong signal about the availability of an option"; Premiere "does not fully support high contrast mode in Windows" — https://www.nngroup.com/articles/low-contrast/ ; https://community.adobe.com/feature-requests-730/high-contrast-mode-in-windows-1327783
   - Agent-first verdict: KEEP — offline farm workers, disabled retakes and inactive stems must stay distinguishable.
   - Rule for Baku: Disabled controls carry a lock/ban icon and "Unavailable" label at ≥3:1; High Contrast raises text to ≥7:1 and borders to ≥3:1 across all panels.

### Discarded as legacy NLE clutter
- Timeline clip label-colour palettes and rollback requests (Premiere Pro) — Baku's shots row uses fixed semantic states, not editor-chosen clip colours.
- Per-channel Record/Solo/Mute button colour customisation (Resolve Fairlight) — manual mixer operation is out of scope; Baku only visualises stem lanes.
- Export-panel issues such as the dim "Quick Export" button and preference-reset/HDR workarounds (Premiere Pro) — export UX is not part of a watch/annotate/steer console.
- Viewer grey-background for spotting blanking after over-cropping (Resolve) — matte/edge QC is finishing work; Baku adopts neutral surround only, not blanking inspection.
