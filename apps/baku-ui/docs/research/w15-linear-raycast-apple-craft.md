## Premium pro-app feel: quiet density, visible actions, hard contrast floors

1. **Low-contrast gray sold as calm** (apps: Linear, Raycast)
   - Evidence: Linear's muted text `#62666d` on `#08090a` measures 3.45:1; Raycast's faint text measures 3.75:1 — https://uxmachine.app/en/cases/linear-2026-09-14-081300-en
   - Agent-first verdict: KEEP — muted secondary text is core to calm, but a 3.4:1 token cannot carry timecodes, takes, or lint messages.
   - Rule for Baku: body and values ≥4.5:1, large headings ≥3:1, hairline borders ≥1.5:1; ship a high-contrast theme generated from tokens, not hand-picked.

2. **Keyboard-first hides the controls it replaces** (apps: Raycast, Linear, Things 3)
   - Evidence: Raycast's action panel was "hidden behind a small button and is easy for new users to miss." — https://www.raycast.com/blog/a-fresh-look-and-feel
   - Agent-first verdict: ADAPT — shortcuts accelerate experts, but the console cannot depend on memorized shortcuts.
   - Rule for Baku: persistent action bar shows 3–5 contextual actions with key glyphs; `?` opens a searchable cheat sheet; every pointer action has a keyboard equivalent and vice versa.

3. **One accent color used everywhere** (apps: Linear, macOS)
   - Evidence: Linear's redesign cut "blue in the neutrals" and got "stronger contrast for content" in both themes. — https://frontenddesignbasics.vercel.app/docs/cases/linear-redesign
   - Agent-first verdict: KEEP — one accent makes selection and agent activity legible; decoration dilutes it.
   - Rule for Baku: one accent reserved for selection, focus, and agent-live state; no accent on static icons or headings; red/amber/green only on lint/status chips.

4. **Dense rows without visual hierarchy** (apps: Linear, Things 3, Xcode)
   - Evidence: Named failure mode: "Density without hierarchy… packing more rows onto a screen only helps if the eye knows where to land first." — https://designify.design/blog/linear-style-design
   - Agent-first verdict: KEEP — a director scans shots and takes fast; density needs brightness tiers and spacing.
   - Rule for Baku: three type sizes only (11px group labels, 13px rows, 15px titles), tabular numerals for frame/timecode; 32px timeline rows; selected row gets a surface step plus 2px accent bar, not text color alone.

5. **Cloning Linear's skin instead of its method** (apps: Linear-inspired sites)
   - Evidence: Squint test of four Linear-inspired sites: "I'm not sure I can [tell they are 4 different websites]." — https://rectangle.substack.com/p/the-linear-effect
   - Agent-first verdict: DISCARD the skin — glow gradients and generic dark cards signal template, not film craft.
   - Rule for Baku: zero gradients or glows inside the console; one owned motif (film-strip shot thumbnails plus stem-colored audio lanes); test on the hardest screen: 1440×900 with 24 shots, 4 stems, open inspector.

6. **Translucent chrome over moving picture** (apps: macOS Tahoe, Logic Pro)
   - Evidence: Low-vision user reports Logic Pro Mixer "dbfs scale" labels have fonts "too similar to the background"; Reduce Transparency hid controls. — https://forums.macrumors.com/threads/liquid-glass-for-the-visually-impaired.2466869/
   - Agent-first verdict: DISCARD — blur over video, waveforms, or dB meters changes with content underneath and becomes unreadable.
   - Rule for Baku: panels, inspector, timeline, and loudness meter are opaque; no backdrop blur behind text; overlays ≥92% opaque with 1px hairline; one toggle forces opaque mode.

7. **Motion that delays repeated review actions** (apps: Xcode, macOS)
   - Evidence: Xcode tooltips covered the next control; users had to "wait 2 interminable seconds for it to fade away." — https://www.mail-archive.com/xcode-users@lists.apple.com/msg02624.html
   - Agent-first verdict: ADAPT — motion may clarify state changes, never scrubs, playback, or row selection.
   - Rule for Baku: 0ms animation on playhead, scrubbing, playback, and shot selection; ≤120ms for toggles/toasts; ≤200ms for tab/panel changes; no bounce; reduced-motion removes transforms.

8. **Single-window layout crushes the subject** (apps: Xcode, Final Cut Pro X)
   - Evidence: Xcode 4 criticism: content "clipped by two giant outline views on the left and the column… filled with inspector tabs on the right." — https://mjtsai.com/blog/2022/01/29/xcode-through-the-years/
   - Agent-first verdict: ADAPT — a trailing inspector fits review, but it must collapse, resize, and remember width.
   - Rule for Baku: trailing inspector 280–400px (ideal 320), collapsible from toolbar, width persisted; four equal text-only segments Shot | Audio | Retakes | Farm (≤5, no icon/text mixing); Scene is a separate mode so viewport keeps ≥60% width.

9. **Actions look decorative when clickable** (apps: Linear site, Things 3)
   - Evidence: Adam Silver on Linear's page: "I had no idea that you could even click those things. They don't look clickable." — https://www.linkedin.com/posts/adamsilverhq_ive-just-seen-the-new-linear-landing-page-activity-7428063371603685376-VkA7
   - Agent-first verdict: ADAPT — retakes, pins, cancel job, and copy-context must read as controls without hover.
   - Rule for Baku: every clickable row/control shows a 1px border or icon at rest; focus is a 2px accent ring; Cancel job is a labeled button ≥32px high, never icon-only; pinned retakes show pin plus frame number inline.

### Discarded as legacy NLE clutter
- Track patching and magnetic-timeline debates (FCPX): Baku displays fixed stem lanes for review, not clip assembly.
- Trim, ripple, blade, effect stacks, bins, transitions: human keyframing owned by the agent; the console only inspects and steers results.
- Things 3's Magic Plus drag-to-create: charming on touch, but a hidden pointer gesture; Baku needs an explicit Pin Retake button with revision/shot/take/frame fields.
- OMF export, multicam, codec and delivery settings from FCPX complaints: farm plumbing; expose job state and cancel only.
