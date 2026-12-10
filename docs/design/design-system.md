# Design system

The specs every part of StarScript Desktop's UI is built from. This file is new and grows as
issues settle more of the UI. Tokens (color, type, spacing, radii) are in `theme.rs` and
`ui-handoff/tokens.json`. One-off decisions stay in `standards.md`, and preset rows are in
`presets.md`.

## Panels

The Land Brush panel is the reference: every Panel (the Properties panel for each tool and
Object, the Map panel, the Layers panel) is laid out the way it is.

### Padding

- Every row in a Panel starts **12 pt** (`SPACING[4]`) from the panel's left edge and ends
  12 pt from its right edge: the header, mode buttons, hints, fields, sliders, tabs, headings,
  thumbnails and Customize rows. In the 288 pt Properties panel this leaves 264 pt for content.
- The inset is `theme::PANEL_INSET_X`, applied once by the panel. A row adds no left or right
  space of its own. In an egui `horizontal`, an `add_space` before the first widget is followed by
  `item_spacing.x` (8 pt), so "8 pt" becomes 16 pt. Don't pad rows that way.
- Only dividers span the full panel width (`theme::panel_rule`).
- Every section has equal top and bottom padding: **12 pt** (`SPACING[4]`), so a rule has the
  same space above and below it. Rows in a section are **8 pt** (`SPACING[3]`) apart, and groups
  on a tab's page 12 pt apart. A row adds no vertical space of its own: no `add_space` above or
  below a row to space it out, and the last row of a section gets no extra space after it.

### Header

| Part | Spec |
| --- | --- |
| Height | 34 pt (`metrics::PANEL_HEADER`), with a full-width rule under it |
| Icon | The tool's or Object's icon, 16 pt (`icons::GRID`), its box starting at the 12 pt inset, vertically centered |
| Title | `HEADING` (13 pt), strong, 6 pt (`SPACING[2]`) after the icon |
| Color | Icon and title are always `text_primary`, never tinted by state or mode (issue 976) |
| Mode chip | `shell::mode_chip` at the right, its right edge at the 12 pt inset. `CAPTION` (11 pt), padding 6 × 3 pt, radius `RADIUS_CHIP` (3 pt). Accent for a mode, danger for an erase mode |

A header without an icon (`shell::panel_header`) puts its title at the 12 pt inset.

### Selected Layer

A tool panel that acts on the selected Object shows it in its own section under the header:
its name, then the Layer actions.

- **Name row.** The parent Group's icon (16 pt, `text_tertiary`), then "Group › Object" in
  `CAPTION`: the Group in `text_tertiary`, the Object in `text_secondary`. An Object at the top
  level shows only its own name.
- **Nested Groups.** Only the parent Group is named. The Groups above it collapse to "… ›"
  before it.
- **Long names.** The row never runs past the 12 pt inset. The Group name gives up its room
  first, down to about 4 letters, then the Object name truncates with "…". The Object name keeps
  up to about 72% of the row. Hovering the row shows the full path ("World › Varn › Coast ›
  Isle of Fen").
- **Layer actions.** Under the name row, across the content width: Opacity (96 pt), then Hide,
  Lock, Pin and Show Bounds sharing the rest of the row, 4 pt apart, with no divider. They are the
  Layers panel's settings-row controls and behave the same: Lock disables Pin, and Opacity and
  Hide are for Groups, so they are disabled when the selection is an Object. The Layers panel's
  settings row is the same row: no divider before Show Bounds there either.
- **No Layer yet.** When the tool is picked and nothing has been painted, so there is no
  Layer, the name row shows the info icon (16 pt, `text_tertiary`) and "Click the Canvas to create
  a Layer." in `CAPTION`, `text_tertiary`. The Layer actions stay in place, all disabled. The
  section keeps its rule.
- A full-width rule under the section separates it from the modes.

### Modes

A tool with modes shows them as a row of icon buttons (`prop_widgets::mode_buttons`), never as
a dropdown or a text list.

- Each button is 40 × 32 pt, radius `RADIUS_FIELD` (4 pt), with an 18 pt icon and its name as a
  tooltip. Buttons are 4 pt apart and the row starts at the 12 pt inset.
- The selected button has an accent fill and ring (danger for an erase mode). The others are
  `bg_raised` with a `border_subtle` ring.
- A hint in `CAPTION`, `text_tertiary`, sits under the row: how to reach the other mode, or what
  the selected mode does.
- The mode's controls (Size, Irregularity...) sit straight under the hint, in the same section:
  no border and no heading between the modes and their controls.

### Sections

- A tool's panel has, under its header: the Selected Layer section (when an Object is
  selected), the mode section (modes, hint, the mode's controls) and the tab section (tabs and
  the tab's page). A full-width rule separates each from the next. There are no other borders in
  a tool's panel.
- No rule between the tabs and their page (`segmented_tabs` with `rule_below` off) (issue 977).

### Tabs

A Panel splits its properties into pages with segmented tabs (`prop_widgets::segmented_tabs`),
like the Land Brush's Fill and Shore.

- The track spans the content width (12 pt insets), `bg_field` with a `border_subtle` stroke,
  radius `RADIUS_POPOVER` (8 pt). The selected tab is a `bg_raised` thumb with a `border_strong`
  stroke, radius `RADIUS_BUTTON` (6 pt), that slides between tabs.
- Each tab has a 14 pt icon and a `HEADING` label. The selected tab's icon is accent and its
  label `text_primary`; the others are `text_secondary`.

### A tab's page

- A tab's page is a series of groups (Roughness, Style). Each group has a heading
  (`prop_widgets::plain_section`: `HEADING`, strong, `text_primary`) with no rule under it.
- Groups are separated by white space (12 pt above each heading), never by a border (issue 977).
- A heading under a tab doesn't repeat the tab's name: the tab already says what the page is
  about. On the Shore tab the group is "Style", not "Shore style". On the Map panel's Shores tab
  the groups are "Landmass" and "Lake", not "Landmass shore" and "Lake shore".

### Customize dropdowns

- Only the main choice shows on a page: the preset thumbnails, or a group's one or two key fields.
- Advanced and customizable properties are always hidden in a "Customize <name>" dropdown
  (`prop_widgets::customize_row`) under that choice, closed until it is opened. Preset rows
  follow `presets.md`.
- The Customize row's chevron lines up with the thumbnails and heading above it, at the 12 pt
  inset.
