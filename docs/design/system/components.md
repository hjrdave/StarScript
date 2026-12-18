# Components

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

![Toggle button states: Brush on, Select and Lasso off](../design-system/toggle-selected.png)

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

![Search field, idle](../design-system/search-idle.png)

![Search field, focused](../design-system/search-focused.png)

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

![Numeric field: plain, hover, typing, Mixed, inherited, overridden](../design-system/numeric-field.png)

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

![Slider: plain and dragging](../design-system/slider.png)

- Dragging is one gesture; clicking the track is one step. Arrow keys nudge (Shift ×10,
  Option/Alt ×0.1); a double-click resets to the default.
- `ScrubSpec::logarithmic` for sizes, where small values need more of the track.
- `slider` can show Mixed, but no slider in the app is shared by several selected Objects yet,
  so the picture has no Mixed state.
- The label is painted at the row's left edge, at the Panel's inset.
- `ScrubSpec::shown_as` shows a word in the box in place of the number, for a setting whose
  number means nothing on its own: the Landmass Wizard's Feature size ("Small", "Medium",
  "Large"). Typing still takes a number (issue 1166).

### Color swatch and picker

`prop_widgets::swatch` (and `swatch_shown_as`, `swatch_field`, `swatch_named`,
`swatch_beside_opacity`): a color chip and its hex in one field. Clicking opens a popover with
the picker; a drag in the picker is one gesture. With `optional`, the popover also offers
"None".

![Color swatches and the picker popover](../design-system/color-swatch.png)

### Segmented control and segmented tabs

- `prop_widgets::segmented`: two to four short text choices in a field-height track: the
  Stamp tool's Place on ("Land / Water / Both") and Variant ("Random / Cycle / Fixed")
  (issue 1007).
- `prop_widgets::segmented_stack`: the same options one under another, each the full field
  width, for choices too long to sit side by side: the Grid's Draws ("Over everything / Under
  Labels / Under Stamps", issue 1184).
- `prop_widgets::segmented_tabs`: a Panel's pages, with an icon on each tab. The track spans the
  content width; the selected tab is a raised thumb that slides (see [Tabs](layout.md#tabs)).

![Segmented control and segmented tabs](../design-system/segmented.png)

### Mode chip

`shell::mode_chip`: a small rounded label at the right of a Panel header naming the tool's
mode. `CAPTION`, `RADIUS_CHIP`, `gold_subtle` fill with `gold_text`, or `danger` for an erase
mode. Named "Mode: <mode>" for assistive tools (issue 976).

![Mode chip: a mode and an erase mode](../design-system/mode-chip.png)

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

![Preset row: chosen, and customized with the pencil](../design-system/preset-row.png)

### Customize dropdown

`prop_widgets::customize_row`: a chevron, the sliders icon and "Customize <name>", which shows
or hides the advanced fields under it. Closed until opened, then remembered for the session. The
reset icon at its right end puts every value back to the preset (see
[Customize dropdowns](layout.md#customize-dropdowns)).

![Customize dropdown: closed, open, and with reset](../design-system/customize-dropdown.png)

### Dropdowns and menus

- A choice from a list too long for a segmented control is an egui `ComboBox`, styled by
  `theme::install`.
- The menu bar is data in `chrome/menu.rs`: the egui menu bar and the native macOS menu are
  built from the same list, and `menu::shortcut` is what the keyboard handler reads, so an
  item's shortcut label is the key that runs it.
- A right-click menu (the Layers rows) lists actions with the same names and verbs as the menu
  bar.

![A dropdown, and the Layers row's right-click menu](../design-system/dropdown-menu.png)

### Tooltips

- Every icon-only button has one: its name, and its shortcut where it has one ("Land Brush
  (B)").
- A disabled control says why on hover (`on_disabled_hover_text`: "Unlock it first to change
  the pin").
- A label or name that truncates shows in full as a tooltip; the Selected Layer's name row
  shows the full path.

![Tooltips: with a shortcut, on an icon button, and on a disabled control](../design-system/tooltip.png)

### Toast

`chrome/toast.rs`: a notice floating at the top of the Canvas, 420 pt wide. A notice stays
5 seconds, an error 10, and the time stops while the pointer is over it. It may carry one
action. Use a toast for something that happened and needs no answer (see
[Toasts or dialogs](patterns.md#toasts-or-dialogs)).

![Toasts: a notice, an error, and one with an action](../design-system/toast.png)

`toast::banner` draws in a toast's frame a notice that stays for as long as a state lasts, such
as the Landmass Wizard's "Preview: 7 Landmasses, replacing 3". Toasts show under it (issue 1166).

### Dialog

`dialogs/dialog.rs` (`dialog::show`): every modal shares its frame. `bg_raised` with a
`border_strong` stroke, `RADIUS_DIALOG`, `shadow_e3`, 20 pt inner margin, over `SCRIM`. The
title is in the title style; the button row has the primary action on the right in the accent.
Escape or a click on the scrim cancels.

An action that deletes or overwrites something uses `dialog::danger_button` in that place: the
`danger` color with `bg_window` text, like the accent button's. The theme's text color can't be
read on it.

![The unsaved changes dialog](../design-system/dialog.png)

A large dialog, one with a preview or more settings than fit in a single column, has two columns
instead of scrolling (issue 1174). New Map (`dialogs/new_map/layout.rs`) is the example:

- The preview has the left column, as tall as the dialog allows, on `bg_canvas`, with its caption
  and figures under it. Choices and settings go on the right, as `field_row`s in the shared 80 pt
  label column, 8 pt apart. The columns are 24 pt apart.
- The contents have one size, whatever is chosen, made for every row showing at
  `metrics::MIN_WINDOW` (1024 × 640) with the button row on screen. A setting that shows more
  rows never resizes the dialog.
- Only a list of unknown length scrolls, in its own area: the template cards show two rows.
- An error goes by what it is about and takes room from that, not from the settings or the
  button row: an unreadable template's message takes the second row of cards, and a size or
  scale that isn't valid replaces the figures under the preview.

### Asset card and thumbnail

- `asset_browser::asset_card`: the chosen Asset in a Panel. A 40 pt thumbnail on `thumb_bg`,
  the name and a subtitle, and trailing controls, in a `bg_raised` card with `RADIUS_BUTTON`.
- Asset thumbnails in a grid sit on `thumb_bg` (`thumb_bg_light_art` for light art).

![An Asset card and Asset thumbnails](../design-system/asset-card.png)

### Layer row

`layer_tree/row.rs`: one 26 pt row (`metrics::LAYER_ROW`) of the Layers panel. The chevron, the
kind icon, the name, then trailing indicators. Selected rows get the accent fill; hidden rows
a slashed eye; a lock from a Group above shows a dashed padlock and can't be changed on the row.
Groups indent 14 pt a level.

![Layer rows: plain; hover; hidden, selected, locked, and locked from a Group above](../design-system/layer-row.png)

### Layer actions

`layer_tree::layer_actions`: Opacity, Hide, Lock, Pin and Show Bounds of the selected Layers,
shared by the Layers panel's settings row and the Land and Water Brushes' Selected Layer
sections, so they act the same (issue 995).

![Layer actions in the Layers panel and in the Selected Layer section](../design-system/layer-actions.png)
