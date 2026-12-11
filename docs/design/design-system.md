# Design system

The design standard for StarScript Desktop: what a person or an agent follows to build a Panel,
tool or dialog that matches the rest of the app, and what a reviewer checks a UI PR against
(issue 994). It is the one place UI rules live.

- **Rules point at code.** Each rule names the token in `apps/desktop/src/chrome/theme.rs` or the
  shared widget (`prop_widgets`, `shell`, `search_box`, `toast`, `dialog`) that implements it.
  Build with those, never with a hand-picked color, size or `add_space`.
- **History stays traceable.** A rule settled in an issue keeps its issue number. The folders
  beside this file (`layers-panel/`, `map-panel/`...) keep each feature's mockups and
  prototypes; [Decision history](#decision-history) links them.
- **The code is the default.** The rules describe what the app does now. Where the app and
  `ui-handoff/` disagree, this file wins; [Conflicts](#conflicts) lists each case and how it
  was settled. The owner's references (the pictures in `design-system/`) override both.
- **New rules go here.** When an issue settles a UI rule, add it to its section with the issue
  number. `standards.md` is only a pointer to this file. Preset rows keep their detail in
  `presets.md`.

## Foundations

### Color roles

Custom widgets read colors from `theme::palette(ctx)`, never from egui's `Visuals`.
`theme::install` sets `Visuals` so stock egui widgets match. Dark is the default; a light
system theme is followed, and there is no switch in the app. Every color comes in both themes:

![Every palette token in the dark and light themes](design-system/colors.png)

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
  the text (see [Accessibility](#accessibility)).
- `bg_tool_section` is in the palette but unused: tool sections are not tinted (see
  [Conflicts](#conflicts)).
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
where [Copy](#copy) says otherwise.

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

## Layout

### Window anatomy

From top to bottom: the title bar with the tab strip (`metrics::TITLE_BAR_WITH_TABS`, 37 pt),
then the left sidebar, the Canvas and the Properties panel, then the status bar
(`metrics::STATUS_BAR`, 24 pt).

- **Left sidebar**: the rail (`LAYERS_PANEL_RAIL`, 64 pt) with the Layers, Map, Artboards and
  History sections, and the open section's Panel beside it (`SIDEBAR_WIDTH`, 288 pt).
- **Properties** (`PROPERTIES_PANEL_WIDTH`, 288 pt) on the right.
- Both Panels have a fixed width and can't be resized (issue 941). No row may push a Panel
  wider: text wraps or truncates.
- Undo, zoom and export are in the menu bar, not in toolbar buttons.

### Panels

The Land Brush panel is the reference: every Panel (the Properties panel for each tool and
Object, the Map panel, the Layers panel) is laid out the way it is. The Water Brush panel is
the second reference tool panel, with the same layout: header, layer row, mode section (Lake,
Erase, River), then the Fill and Shore tabs (issue 1005). Its layer row follows the mode: Lake
shows the selected Lake, River the selected River, and Erase whichever of the two was selected
last.

The Stamp tool follows the same layout (issue 1007): header (chip Stamp or Erase), the layer row
for the Group new Stamps go into, then one section with no rules inside it: the Stamp and Erase
mode buttons, the hint, the Asset card, then the Stamp (Scale, Place on, Direction), Scatter
(Size, Density, Spacing) and Randomize (Variant, Size jitter, Tilt jitter) groups under plain
headings. Erase shows only Size. It has no tabs and no header reset.

#### Padding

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

#### Header

| Part | Spec |
| --- | --- |
| Height | 34 pt (`metrics::PANEL_HEADER`), with a full-width rule under it |
| Icon | The tool's or Object's icon, 16 pt (`icons::GRID`), its box starting at the 12 pt inset, vertically centered |
| Title | `HEADING` (13 pt), strong, 6 pt (`SPACING[2]`) after the icon |
| Color | Icon and title are always `text_primary`, never tinted by state or mode (issue 976) |
| Mode chip | `shell::mode_chip` at the right, its right edge at the 12 pt inset. `CAPTION` (11 pt), padding 6 × 3 pt, radius `RADIUS_CHIP` (3 pt). Accent for a mode, danger for an erase mode |

A header without an icon (`shell::panel_header`) puts its title at the 12 pt inset.

#### Selected Layer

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
  Hide apply to every selected Layer, Group or Object (#1003). The Layers panel's
  settings row is the same row: no divider before Show Bounds there either.
- **Show Bounds.** The bounding box is drawn only while Show Bounds is on. Selecting a Layer,
  the active tool and the other toggles never draw it. Resize handles are drawn, and scaling
  works, only while Show Bounds is on and Pin and Lock are both off. The rotate and arch knobs
  hang off the box, so with Show Bounds off they are hidden too (issue 1002).
- **No Layer yet.** When the tool is picked and nothing has been painted, so there is no
  Layer, the name row shows the info icon (16 pt, `text_tertiary`) and "Click the Canvas to create
  a Layer." in `CAPTION`, `text_tertiary`. The Water Brush names what a click makes: "Click the
  Canvas to create a Lake." or "… a River.", and in Erase "Erase cuts every Lake and River it
  touches." (issue 1005). The Stamp tool says "Click the Canvas to place Stamps." (issue 1007).
  The Layer actions stay in place, all disabled. The section keeps its
  rule.
- **With no Layer, the tabs set the next one.** The Fill and Shore tabs then edit what the next
  Landmass, Lake or River is made with, with no Undo step. Erase makes nothing, so it shows no
  tabs.
- A full-width rule under the section separates it from the modes.

#### Modes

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

#### Sections

- A tool's panel has, under its header: the Selected Layer section (when an Object is
  selected), the mode section (modes, hint, the mode's controls) and the tab section (tabs and
  the tab's page). A full-width rule separates each from the next. There are no other borders in
  a tool's panel.
- No rule between the tabs and their page (`segmented_tabs` with `rule_below` off) (issue 977).
- **A selected Label** follows the Land Brush layout (issue 1006): the header, the Selected
  Layer section (name row and Layer actions, so a Label's Opacity is its Object opacity), a rule,
  then one Style section. Style is a plain heading with a ⋯ button at its right end (New style
  from this Label, Update style, Manage Label styles), the Label styles as a preset row, then
  the "Layout" group (Rotation and Arch, then Align) under the Customize row. No other headings
  or rules.
- **A Label's text is edited only on the Canvas**: placing one with the Label tool, double-
  clicking one, or Enter with one selected opens it. The Properties panel has no text box for it
  (issue 1006).

#### Tabs

A Panel splits its properties into pages with segmented tabs (`prop_widgets::segmented_tabs`),
like the Land Brush's Fill and Shore.

- The track spans the content width (12 pt insets), `bg_field` with a `border_subtle` stroke,
  radius `RADIUS_POPOVER` (8 pt). The selected tab is a `bg_raised` thumb with a `border_strong`
  stroke, radius `RADIUS_BUTTON` (6 pt), that slides between tabs.
- Each tab has a 14 pt icon and a `HEADING` label. The selected tab's icon is accent and its
  label `text_primary`; the others are `text_secondary`.

#### A tab's page

- A tab's page is a series of groups (Roughness, Style). Each group has a heading
  (`prop_widgets::plain_section`: `HEADING`, strong, `text_primary`) with no rule under it.
- Groups are separated by white space (12 pt above each heading), never by a border (issue 977).
- A heading under a tab doesn't repeat the tab's name: the tab already says what the page is
  about. On the Shore tab the group is "Style", not "Shore style". On the Map panel's Shores tab
  the groups are "Landmass" and "Lake", not "Landmass shore" and "Lake shore".
- A preset row under a heading has no caption: the heading names it. The thumbnails sit straight
  under the heading, then the Customize row, each 8 pt apart (issue 1004). Captions inside an
  open Customize dropdown, such as the Background's field groups, stay.

#### Customize dropdowns

- Only the main choice shows on a page: the preset thumbnails, or a group's one or two key fields.
- Advanced and customizable properties are always hidden in a "Customize <name>" dropdown
  (`prop_widgets::customize_row`) under that choice, closed until it is opened. Preset rows
  follow `presets.md`.
- The row always names a preset. A look that matches none (a template's own Lake shore) is named
  for the first preset offered, e.g. "Customize Classic", never "Customize shore" (issue 1004).
- The Customize row's chevron lines up with the thumbnails and heading above it, at the 12 pt
  inset.

### Canvas overlays

- The tool dock and the zoom control share a vertical center line. The zoom control stays
  fixed, `ZOOM_BAR_BOTTOM_OFFSET` above the Canvas's bottom edge. The dock is anchored by its
  center on the zoom control's center line, so it moves to match whatever their heights
  (issue 974).
- Overlays sit over the Canvas only, never over a Panel.

### Responsive and collapse

- The window is at least `MIN_WINDOW` (1024 × 640 pt).
- When the window is too narrow for both Panels, a Panel collapses to its rail. Clicking the
  rail opens the Panel over the Canvas (`app/frame.rs` `show_overlays`); Properties opens as a
  floating inspector at the top right. A click outside closes it.
- A Panel the user collapsed stays collapsed; the user's choice wins over the automatic one.

## Components

Each component lists when to use it, its states and the function that draws it. Build a new
control from these; if none fits, settle the new one in an issue and add it here. Each has a
picture of its states, captured from the app in the dark theme at 2x (issue 998).

States every control has: **hover** (`hover_fill`, `hover_stroke` or `text_primary`),
**selected/on** (the accent), **disabled** (`text_tertiary` ink, `bg_field` or no fill, and
`ui.add_enabled_ui` so it ignores clicks), **mixed** when several selected Objects differ, and
**focused** for anything typed into.

### Toggle buttons

Every on/off button, and each button of a set of modes, looks like the Land Brush's mode
buttons (owner's reference):

![Toggle button states: Brush on, Select and Lasso off](design-system/toggle-selected.png)

- **Off**: a dark filled square (`bg_raised`) whose `border_subtle` ring barely shows, the icon
  in `text_secondary`.
- **On**: the same square with an accent border (`gold`), a faint accent tint on the fill
  (`gold` at 18%), and the icon in `gold`. An erase mode uses `danger` the same way.
- **Hover**: `hover_fill` with a `border_strong` ring and the icon in `text_primary`.
- **Mixed** (a state that holds for only some of the selection): the on look with a dashed
  outline; its name ends in "(Mixed)".
- Size: 40 × 32 pt with an 18 pt icon for modes; `prop_widgets::ICON_BUTTON` (26 × 24 pt) with a
  14 pt icon in a row of actions. Buttons in a row are 4 pt apart.
- Widgets: `prop_widgets::mode_buttons` (one of several), `mode_toggles` (independent on/off),
  `icon_toggle` and `icon_tristate` (and their `_wide` forms for a row that shares its width).
  All of them, and `icon_action` beside them, paint with `prop_widgets::toggle_colors`; a new
  toggle uses it too (issue 997).
- In an `icon_group` track (a Label's Align, and its Italic and All caps) an off button is the track itself; the
  selected and hovered buttons have the on and hover looks above.
- `chip_toggle` keeps its pill shape, because it carries a word rather than an icon, and uses
  the same colors.
- A one-of-several choice with icons in a field row, such as the Stamp tool's Direction
  (Right, Left, Up, Down), is `mode_buttons` beside the row's label, one on at a time
  (issue 1007).
- Each reads as a radio button or a checkbox with its name and on state, for assistive tools.
- **Switch** (`prop_widgets::switch_row`): a setting that shows more fields while on (a Label's
  Halo). Its name at the left in `BODY`, `text_secondary`, and a 28 × 16 pt pill at the right end
  painted with `toggle_colors`, its knob at the right while on. The whole row is the hit area,
  and it reads as a switch (issue 1006).

### Search fields

Every search control looks like the Layers search (owner's reference), and is drawn by
`chrome/search_box.rs` (`SearchBox`):

![Search field, idle](design-system/search-idle.png)

![Search field, focused](design-system/search-focused.png)

- A rounded field (`RADIUS_BUTTON`), `bg_field`, with a `border_strong` border, 40 pt tall.
- The search icon on the left and the placeholder ("Search Layers") in `text_tertiary`.
- While empty, a `/` keycap on the right: pressing `/` focuses the field. Once there is text, a
  clear button takes its place. In the Layers panel Escape also clears it.
- **Focused**: a `gold` border with a soft `gold_ring` glow outside it, and the icon turns
  `gold_text`.
- The placeholder names what is searched: "Search Layers", "Search maps", "Search names and
  tags". An empty result says so in words ("No Layers match.").

### Numeric field

`prop_widgets::scrub_field`: a number box whose label is the scrub handle.

![Numeric field: plain, hover, typing, Mixed, inherited, overridden](design-system/numeric-field.png)

- Hovering the label shows the scrub cursor; the box itself doesn't change.
- Drag the label to change the value (Shift ×10, Option/Alt ×0.1). Click the value to type one;
  arithmetic works; Enter commits, Escape cancels.
- Values are in `MONO`, the unit at the box's right edge. With a `Handle` the handle sits
  inside the box (the Layers panel's "O" for Opacity).
- The label column is 80 pt wide (`LABEL_COLUMN`) so fields line up; a longer label truncates
  with "…" and shows in full as a tooltip.
- Several selected Objects with different values show "Mixed"; an edit sets them all.
- `number_field` is the whole-number form, with up / down arrows and no slider.

### Slider

`prop_widgets::slider`: a track and a small number box, for settings with a useful range.

![Slider: plain and dragging](design-system/slider.png)

- Dragging is one gesture; clicking the track is one step. Arrow keys nudge (Shift ×10,
  Option/Alt ×0.1); a double-click resets to the default.
- `ScrubSpec::logarithmic` for sizes, where small values need more of the track.
- `slider` can show Mixed, but no slider in the app is shared by several selected Objects yet,
  so the picture has no Mixed state.
- The label is painted at the row's left edge, at the Panel's inset.

### Color swatch and picker

`prop_widgets::swatch` (and `swatch_shown_as`, `swatch_field`, `swatch_named`,
`swatch_beside_opacity`): a color chip and its hex in one field. Clicking opens a popover with
the picker; a drag in the picker is one gesture. With `optional`, the popover also offers
"None".

![Color swatches and the picker popover](design-system/color-swatch.png)

### Segmented control and segmented tabs

- `prop_widgets::segmented`: two to four short text choices in a field-height track: the
  Stamp tool's Place on ("Land / Water / Both") and Variant ("Random / Cycle / Fixed")
  (issue 1007).
- `prop_widgets::segmented_tabs`: a Panel's pages, with an icon on each tab. The track spans the
  content width; the selected tab is a raised thumb that slides (see [Tabs](#tabs)).

![Segmented control and segmented tabs](design-system/segmented.png)

### Mode chip

`shell::mode_chip`: a small rounded label at the right of a Panel header naming the tool's
mode. `CAPTION`, `RADIUS_CHIP`, `gold_subtle` fill with `gold_text`, or `danger` for an erase
mode. Named "Mode: <mode>" for assistive tools (issue 976).

![Mode chip: a mode and an erase mode](design-system/mode-chip.png)

### Preset rows

A row of preset thumbnails (Roughness, Shore style, Fill finish, Background) with a "Customize
<name>" row under it. `presets.md` has the full spec: the pencil on a changed preset
(`preset_pencil`), the reset icons (`reset_icon`, `section_heading`) and which widget each row
uses.

- Thumbnails (`shore_presets::thumbnail_button`, `thumbnail_grid`): the image with its name
  under it, ringed in `gold` when chosen.
- **Label styles** are a preset row (issue 1006): every style in the Map as an "Aa" thumbnail on
  map paper, drawn in that style. "Customize <style>" holds the style's settings in two groups
  with their own resets, Type (Font, Weight and Size, Line and Spacing, Italic and All caps) and
  Color (Fill, the Halo switch with its color and width). The settings that belong to the Label
  (Rotation, Arch, Align) are in a "Layout" group under the Customize row, always shown.

![Preset row: chosen, and customized with the pencil](design-system/preset-row.png)

### Customize dropdown

`prop_widgets::customize_row`: a chevron, the sliders icon and "Customize <name>", which shows
or hides the advanced fields under it. Closed until opened, then remembered for the session. The
reset icon at its right end puts every value back to the preset (see
[Customize dropdowns](#customize-dropdowns)).

![Customize dropdown: closed, open, and with reset](design-system/customize-dropdown.png)

### Dropdowns and menus

- A choice from a list too long for a segmented control is an egui `ComboBox`, styled by
  `theme::install`.
- The menu bar is data in `chrome/menu.rs`: the egui menu bar and the native macOS menu are
  built from the same list, and `menu::shortcut` is what the keyboard handler reads, so an
  item's shortcut label is the key that runs it.
- A right-click menu (the Layers rows) lists actions with the same names and verbs as the menu
  bar.

![A dropdown, and the Layers row's right-click menu](design-system/dropdown-menu.png)

### Tooltips

- Every icon-only button has one: its name, and its shortcut where it has one ("Land Brush
  (B)").
- A disabled control says why on hover (`on_disabled_hover_text`: "Unlock it first to change
  the pin").
- A label or name that truncates shows in full as a tooltip; the Selected Layer's name row
  shows the full path.

![Tooltips: with a shortcut, on an icon button, and on a disabled control](design-system/tooltip.png)

### Toast

`chrome/toast.rs`: a notice floating at the top of the Canvas, 420 pt wide. A notice stays
5 seconds, an error 10, and the time stops while the pointer is over it. It may carry one
action. Use a toast for something that happened and needs no answer (see
[Toasts or dialogs](#toasts-or-dialogs)).

![Toasts: a notice, an error, and one with an action](design-system/toast.png)

### Dialog

`dialogs/dialog.rs` (`dialog::show`): every modal shares its frame. `bg_raised` with a
`border_strong` stroke, `RADIUS_DIALOG`, `shadow_e3`, 20 pt inner margin, over `SCRIM`. The
title is in the title style; the button row has the primary action on the right in the accent.
Escape or a click on the scrim cancels.

![The unsaved changes dialog](design-system/dialog.png)

### Asset card and thumbnail

- `asset_browser::asset_card`: the chosen Asset in a Panel. A 40 pt thumbnail on `thumb_bg`,
  the name and a subtitle, and trailing controls, in a `bg_raised` card with `RADIUS_BUTTON`.
- Asset thumbnails in a grid sit on `thumb_bg` (`thumb_bg_light_art` for light art).

![An Asset card and Asset thumbnails](design-system/asset-card.png)

### Layer row

`layer_tree/row.rs`: one 26 pt row (`metrics::LAYER_ROW`) of the Layers panel. The chevron, the
kind icon, the name, then trailing indicators. Selected rows get the accent fill; hidden rows
a slashed eye; a lock from a Group above shows a dashed padlock and can't be changed on the row.
Groups indent 14 pt a level.

![Layer rows: plain; hover; hidden, selected, locked, and locked from a Group above](design-system/layer-row.png)

### Layer actions

`layer_tree::layer_actions`: Opacity, Hide, Lock, Pin and Show Bounds of the selected Layers,
shared by the Layers panel's settings row and the Land and Water Brushes' Selected Layer
sections, so they act the same (issue 995).

![Layer actions in the Layers panel and in the Selected Layer section](design-system/layer-actions.png)

## Patterns

### A tool's Panel

Header, then the Selected Layer section where the tool acts on one, then the mode section
(mode buttons, the hint, the mode's settings), then the tab section. See [Panels](#panels).

### One or several selected Objects

- One Object: its header names it; its fields edit it.
- Several: the header says what is selected ("2 Landmasses + 1 Lake"); only the settings they
  share show; a field whose values differ shows "Mixed"; an edit sets all of them in one Undo
  step.
- A toggle that is on for only some of them shows the mixed state (see
  [Toggle buttons](#toggle-buttons)).

### Inherited and overridden values

- A value that follows a default (a Landmass's Shore style from the Map's) shows the link
  glyph and a dotted underline.
- An overridden value shows the accent dot before its label, the label in `gold_text` and a
  reset arrow after it.
- Never color alone (`prop_widgets::Provenance`).

### Presets and Customize

Only the main choice shows on a page: the preset thumbnails, or a group's one or two key fields.
Everything else is in a Customize dropdown under it. `presets.md` is the full spec.

### Empty states

Say in a short sentence what is missing and how to add it: "No Layers yet. Draw on the Map, or
right-click here to add a Group.", "Click the Canvas to create a Layer." Put an info icon
before it when it stands in for a row. Controls that need the missing thing stay in place,
disabled.

### Errors and confirmations

- An action that can't run is disabled, and its tooltip says why.
- A Command refused at run time shows an error toast naming what stopped it ("“Group 001” is
  locked").
- Only an action that loses work asks first, in a dialog: unsaved changes, deleting a Group
  with what is in it. Its buttons name the actions ("Don’t Save", "Cancel", "Save").

### Toasts or dialogs

A toast for something that happened (saved, exported, an edit was refused). A dialog only for a
decision the user must make before going on.

## Interaction

### Shortcuts and modifiers

- Every menu item's shortcut is in `chrome/menu.rs`; tool shortcuts are `ToolId::shortcut`; the
  keys that work while drawing are `tools::drawing_keys`. The Keyboard Shortcuts window lists
  all three, so a new shortcut goes in one of them.
- **Shift**: ×10 when scrubbing or nudging; constrain (45° for a River, 15° steps when
  rotating); add to or take from the selection on click.
- **Option / Alt** (`tools::ERASE_MODIFIER`): the other mode of a brush (erase, or Lower for
  Raise); ×0.1 when scrubbing; duplicate on drag; a straight River stretch.
- **Cmd / Ctrl**: the menu shortcuts.
- Escape cancels the gesture in progress, a typed value, or a search.
- The text that names a modifier uses `tools::ERASE_MODIFIER`, so it says "Option" on a Mac and
  "Alt" elsewhere.

### Cursor feedback on the Canvas

The brush cursor is a ring the brush's size; the selection box is `select` (`pinned` or `locked`
when all of the selection is); a stroke in progress shows its outline. The header's mode chip
says what the next stroke does, and changes while the erase modifier is held.

### Dragging

A drag on a field, a slider or the Canvas is one gesture from press to release. Escape during a
drag cancels it.

### Undo

One gesture is one Undo step: a whole drag, one click on a button, one typed value. The Edit
menu names the step with the Command's name ("Undo Add Group"). Picking a tool or opening a
section isn't a step.

## Copy

### Voice

Short and plain. Say what a control does or what happens, in the words of the domain. Hints are
one sentence and end with a period ("Hold Option to get the other mode."). Labels have no period.

### US English

UI text uses US English, and so do docs, doc comments and code identifiers, for one spelling
everywhere (issue 978):

| Write | Not |
| --- | --- |
| Color, colored, coloring | Colour, coloured, colouring |
| Customize, Customized | Customise, Customised |
| License | Licence |
| Center, centered | Centre, centred |
| Canceled, canceling | Cancelled, cancelling |
| Behavior | Behaviour |
| Gray | Grey |

Third-party names keep their own spelling, such as the "Grey Rocks" folder in a Wonderdraft pack.

### Capitalization

- Domain terms are capitalized wherever they appear: Map, Canvas, Artboard, Object, Layer,
  Group, Landmass, Lake, River, Stamp, Label, Asset, Asset pack.
- Labels, headings, hints and tooltips are sentence case ("Size jitter", "Place on",
  "Customize Flat").
- Menu items, Command names (the Undo label) and buttons that run a Command are title case
  ("Zoom to Fit", "Change Default Shore Style", "Split Apart").
- An item that opens a dialog ends in "…" ("Open…", "Manage Label styles…").
- "Artboard" is one word in all UI text (issue 972).

### Domain terms

Use the terms in `CONTEXT.md`, and never their _Avoid_ alternatives: Map (not project), Canvas
(not page), Object (not element or shape), Layer (not container), Group (not folder), Landmass
(not island), Asset (not symbol), Stamp (not instance), Command (not action). "Folder" is only
for real folders on disk.

### Hints and tooltips

- A hint under a control says how to reach what isn't shown, or what the selected mode does.
- A tooltip names the control and its shortcut; for a disabled control, why it is disabled.
- A heading doesn't repeat the name of the tab it is under (issue 995).

## Accessibility

- **Text size**: nothing under `MIN_TEXT` (11 pt).
- **Contrast**: text at least 4.5:1 on the Panels in both themes; `theme.rs`
  `text_contrast_is_at_least_4_5_on_the_panels` checks it.
- **Not color alone**: every state also changes an icon, an outline, a dot or text.
- **Names**: every control has an accessible name and role (`widget_info`), and a toggle
  reports its on state; tests find controls by these names.
- **Keyboard**: fields, sliders and buttons take keyboard focus; `/` focuses a search field;
  every command is in the menu bar, most with a shortcut.
- **Hit targets**: a button is at least `ICON_BUTTON` (26 × 24 pt). The reset icon (20 pt) is
  the smallest target; nothing clickable is smaller.

## Conflicts

Where the code, `ui-handoff/` and earlier rules disagreed, and how each is settled. The handoff
is kept as history; this file wins (issue 994).

| Topic | Handoff | App now | Settled |
| --- | --- | --- | --- |
| Left Panel width | 232 pt, resizable 200–360 | 288 pt, fixed | The app (issue 941) |
| Collapsed rail | 40 pt | 64 pt (`LAYERS_PANEL_RAIL`) | The app |
| Title bar | 30 pt | 37 pt (`TITLE_BAR_WITH_TABS`) | The app |
| UI font | The system font (SF Pro) | Inter, bundled | The app (ADR 0006) |
| Tool section | Tinted `bg_tool_section` | Not tinted; one section with the brush settings | The app (issue 977) |
| Tool dock | 40 pt from the bottom | Centered on the zoom control's line | The app (issue 974) |
| Property sections | Collapsible | Never collapse; advanced fields in Customize | The app (issue 977) |
| Land Brush modes | Draw mode plus Paint / Erase | Six mode buttons | The app |
| Lakes and Rivers | A Lake Brush and a River tool | One Water Brush with Lake, Erase and River modes | Issue 1005 |
| Erasing Stamps | A Stamp Eraser tool | The Stamp tool's Erase mode (E) | Issue 1007 |
| Inherited value | Italic and the link glyph | Dotted underline and the link glyph (no italic face bundled) | The app |
| Panel inset | 8 pt rows, some padded again | 12 pt everywhere | Issue 995 |
| Toggle buttons | Varied | `icon_toggle`, `icon_tristate` (off: `border_strong` outline), `icon_group` (on: raised, `border_strong`) and `chip_toggle` differed from the owner's reference | The reference: all paint with `toggle_colors` (issue 997) |
| Search fields | A search field | `SearchBox` everywhere | The app already matches the reference |

## Decision history

The folders beside this file hold each feature's mockups and prototypes from the issue that
settled it:

| Folder | What it settled |
| --- | --- |
| `art-boards-panel/` | The Artboards Panel and its icon |
| `dock-and-zoom/` | The tool dock and zoom control's shared center line (issue 974) |
| `history-panel/` | The History Panel's step buttons and hover |
| `label-properties/` | The Label Properties Panel |
| `layer-bounds/` | Selection box colors for Pinned and Locked |
| `layers-panel/` | The Layers Panel's rows, states and menu |
| `map-panel/` | The Map Panel's tabs |
| `new-tab/` | The New Tab page |
| `properties-header/` | The Properties header and mode chip (issue 976) |
| `properties-select-only/` | Properties with the Select tool |
| `sidebar-rail/` | The left sidebar's rail |
| `window-buttons/` | The window buttons' inset |
| `ui-handoff/` | The original redesign brief (historical; see [Conflicts](#conflicts)) |
