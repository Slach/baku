# Director Studio design

An open workspace should answer three questions at a glance: **What am I
looking at? Where am I working? What can I do now?** Let the scene or film
answer the first. Keep the other two in one 48 pt bar.

## Put the result at the point of action

- The workspace name opens a left sheet immediately below the trigger.
  Director opens on the right. Never send the eye across the canvas to find
  the result of a click. A shortcut opens the same surface as its button.
- Put live sessions first, projects second, and loose files last. Omit an
  empty Files group. A triangle changes disclosure, the name opens the
  document. Show paths relative to the closest containing project, even
  when the film metadata lives in `edit/film`.
- Keep the canvas size stable between drawers. A drawer appears complete
  on the next frame. Escape or a press outside dismisses the switcher;
  that press must not also select an object or move the playhead.
- Preserve keyboard focus while typing. Give every control a stable AX name
  and a label describing the action, even when only the symbol is drawn.

## Spend space on the work

- Reserve 80 pt for macOS window controls and 16 pt at the trailing edge.
  Test actual painted bounds at 900–2560 pt, including an armed confirmation.
  Collapse secondary labels and worker detail before shortening the work's
  name. Elide long names in the middle so the distinguishing suffix survives.
- Prefer the project's explicit title. Otherwise look past storage folders
  such as `edit/film` for the project name. Label a different session
  separately. Never make people infer which of two unlabeled names is live.
- Show only available actions. No idle Cancel Job, build without an editable
  film, or idle-worker badges. Confirm cancellation in place against the
  displayed job and session. Keep secondary controls in their owning panel.
- Float shading and camera controls on the image. Dock scene transport at
  the bottom of the same surface. Give the frame, range and rate one quiet
  readout. The drag target and the camera must never own the same gesture.
- Keep search and filter counts above the scrolling Outliner. Use distinct
  silhouettes for collections, meshes, cameras, lights, rigs and helpers.
  Search reveals matching branches; clearing it restores the user's tree.
  Attach scene context to a conversation silently.

- Extension tabs use the same inspector controls as the studio. Keep
  numeric values and units beside their sliders, expand choices in place,
  and pair read-only styling with an explicit access label. The selected
  tab stays open while the director picks another object.
- Replaying a known pose should not depend on a network round trip. Keep
  only the newest outstanding scrub target. Reuse the last surface when
  nothing visual has changed.

## Establish a quiet hierarchy

- Use the shared neutral surfaces, ink, spacing and motion tokens. Separate
  surfaces by a single device-pixel edge. Reserve accent for focus, selection
  or a meaningful change; pair error color with words.
- Use 12–13 pt for controls, 16 pt for panel titles and tabular digits
  for changing values. Text needs 4.5:1 contrast; essential marks need 3:1.
  Keep capsule insets even, with concentric corners and equal segment widths.
- Direct manipulation follows the pointer. Do not animate layout on resize.
  Show errors where the correction belongs; keep input intact for retry.

## Frame the shot, not the file

- Start and fit on the active camera's viewing axis, framing the on-set
  geometry. Exclude oversized flat backdrops and parked actors from fit,
  not rendering or explicit selection. C shows the authored camera gate.
- A camera choice changes only the view. Show the full lens list beneath
  the picker, with Free Orbit first. A single camera is a named toggle.
  Build each camera body and its dashed continuation from the same lens,
  sensor fit, shift and axes as its view. Reserve amber and a filled up mark
  for the active camera. Hide the camera we are looking through.
- Size live rendering to the full backing-pixel pane under the HUD. Extend
  the clay horizon to the top edge. In a camera view, render beyond the
  outlined gate instead of adding bars or stretching the shot.
- Render is a toggle, not a workspace. Its label stays fixed. Shading,
  orbit, pan and dolly resume live interaction.
- Scale zoom, depth precision and ambient occlusion to the subject. Preserve
  a hand-composed orbit through edits. In a still frame, broad clay surfaces
  must read as continuous tones, without stippled shadows.
- Before shipping, inspect a real scene at normal and narrow widths. Test
  hit regions as well as pixels: the HUD owns its buttons, not the canvas.
