# Foundations

### Color roles

Custom widgets read colors from `theme::palette(ctx)`, never from egui's `Visuals`.
`theme::install` sets `Visuals` so stock egui widgets match. Dark is the default; a light
system theme is followed, and there is no switch in the app. Every color comes in both themes:

![Every palette token in the dark and light themes](../design-system/colors.png)

| Role | Tokens | Use for |
| --- | --- | --- |
| Surfaces | `bg_window`, `bg_chrome`, `bg_panel`, `bg_raised`, `bg_field`, `bg_canvas` | Window, title and tab strip, Panels, raised controls (buttons, cards, dialogs), text and number fields, the space around the Canvas |
| Tabs | `tab_active`, `tab_hover`, `tab_divider` | The title-bar tab strip only |
| Lines | `border_subtle`, `border_strong` | Rules and quiet outlines; outlines that must read as a control's edge |
| Text | `text_primary`, `text_secondary`, `text_tertiary` | Titles, values and headings; labels and unselected tabs; hints, captions and disabled text |
| Accent | `gold`, `gold_text`, `gold_subtle`, `gold_ring` | The selected or active state: rings and icons, accent text, the accent's tinted fill, focus glow. "Gold" is the field name; the color is the logo purple |
| Selection on the Canvas | `select`, `pinned`, `locked`, `clip` | The selection box (plain, all Pinned, all Locked) and Clip markers |
| Status | `warn`, `danger`, `ok` | Warnings (off the boards), erase modes and destructive actions, success |
| Hover | `hover_fill`, `hover_stroke` | The hover state of any control |
| Thumbnails | `thumb_bg`, `thumb_bg_light_art` | Behind Asset thumbnails, so line art shows |

- State is never shown by color alone: each state also changes an icon, an outline, a dot or
  the text (see [Accessibility](accessibility.md)).
- `bg_tool_section` is in the palette but unused: tool sections are not tinted (see
  [Conflicts](conflicts.md)).
- Light values that `tokens.json` doesn't give are derived, as `theme::LIGHT_DERIVED` lists.

### Type

Inter for the UI and JetBrains Mono for numbers, both bundled (ADR 0006). `theme::ui_family()`
and `theme::mono_family()` name them.

| Token | Size | Use for |
| --- | --- | --- |
| `TITLE` | 15 pt | Dialog titles |
| `HEADING` | 13 pt | Panel header titles (strong), group headings in a section (strong), tab labels |
| `BODY` | 12 pt | Field labels, values in text, buttons, list rows |
| `CAPTION` | 11 pt | Hints, captions, the name row, chips, the status bar |
| `MONO` | 11 pt | Numbers in fields (`mono_family`) |

`MIN_TEXT` is `CAPTION`: no text is smaller than 11 pt. Use sentence case everywhere except
where [Copy](copy.md) says otherwise.

### Spacing

`theme::SPACING` is the only scale: 2, 4, 6, 8, 12, 16, 20, 24, 32 pt (`SPACING[0]` to
`SPACING[8]`).

- 12 pt (`SPACING[4]`, `PANEL_INSET_X`): a Panel's left and right inset, and a section's top and
  bottom padding.
- 8 pt (`SPACING[3]`): between rows in a section.
- 6 pt (`SPACING[2]`): between an icon and its label.
- 4 pt (`SPACING[1]`): between buttons in a row of buttons.
- Space between rows comes from the section (`prop_widgets::panel_section`) and `item_spacing`,
  not from `add_space` in each row (issue 995).

### Radii

| Token | Radius | Use for |
| --- | --- | --- |
| `RADIUS_CHIP` | 3 pt | Mode chips, keycaps, badges |
| `RADIUS_FIELD` | 4 pt | Fields, mode buttons, icon buttons |
| `RADIUS_BUTTON` | 6 pt | Buttons, search fields, cards, a segmented tab's thumb, hover fills |
| `RADIUS_POPOVER` | 8 pt | Popovers, a segmented tabs track |
| `RADIUS_DOCK` | 10 pt | The tool dock |
| `RADIUS_DIALOG` | 12 pt | Dialogs |

### Elevation

| Token | Use for |
| --- | --- |
| `shadow_e1()` | The cursor HUD and tooltips |
| `shadow_e2()` | Popovers, menus, the tool dock |
| `shadow_e3()` | Dialogs, over `SCRIM` |

Panels are flat: a Panel opened over the Canvas gets a border and its own shadow
(`app/frame.rs` `overlay_frame`), nothing else in a Panel casts one.

### Icons

- One SVG per icon in `apps/desktop/icons/`, on a 16 pt grid with a 1.5 pt stroke, round caps
  and joins, white on transparent. `chrome/icons.rs` rasterizes them into atlases and tints them
  when drawn.
- Sizes: `icons::GRID` (16 pt) in Panels, 14 pt inside icon buttons and tabs, 18 pt in mode
  buttons, `TOOL_GRID` (20 pt) in the tool dock, `RAIL_GRID` (24 pt) in the sidebar rails.
- A new icon is drawn on the same grid, added to the `icons!` table in `icons.rs`, and gets
  an accessible name there.
- A brush's dock icon is a shape on the Land Brush icon's base bar. The Water Brush's
  (`water-brush.svg`) is a water drop on that bar, so it doesn't look like the Lake or River
  icon its mode buttons use (issue 1005).
- Every icon-only button has an accessible name and a tooltip saying what it does.
