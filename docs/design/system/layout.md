# Layout

### Window anatomy

From top to bottom: the title bar with the tab strip (`metrics::TITLE_BAR_WITH_TABS`, 37 pt),
then the left sidebar, the Canvas and the Properties panel, then the status bar
(`metrics::STATUS_BAR`, 24 pt).

- **Left sidebar**: the rail (`LAYERS_PANEL_RAIL`, 64 pt) with the Layers, Map, Artboards and
  History sections, and the open section's Panel beside it (`SIDEBAR_WIDTH`, 288 pt). A tool
  used far less than those, such as the one-time Landmass Wizard, goes last on the rail, under
  a rule that sets it apart (`SidebarSection::set_apart`), not in the tool dock (issue 1166).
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

The Cartography tool follows it too (issue 1194): header (chip Select, Windrose or Scale Bar),
the layer row for the selected Windrose or Scale bar, then one section with the Select,
Windrose and Scale Bar mode buttons and the mode's hint. With none selected, the layer row says
"Click a Windrose or Scale Bar to select it." in Select, or "Click the Canvas to place a
Windrose." (or "a Scale Bar."), with the Layer actions disabled. In Select a drag moves the
box, a corner handle resizes (a Windrose's size, a Scale bar's height) and the knob turns it.
Under the hint come the settings sections of the mode's kind (issue 1198): the Windrose's (Size
and Rotation, then the Rose and Rhumb Lines tabs) or the Scale bar's (Length and Unit, then the
Style and Numbers tabs), and in Select those of the selected kind. With none selected they edit
the settings for the next one placed, which is no Undo step; with one selected they edit it, and
the next one starts from its settings. In Windrose and Scale Bar mode the one a click would place
follows the pointer at 60% opacity, a Windrose with its rhumb lines (a rose drawn from an Asset
shows as the star until placed) and a Scale bar centered on it, and a click
places it in the Group new Stamps go into, as one Undo step, and selects it.

The Path tool follows it too (issue 1205): header (chip Select, Draw or Edit Points), the layer
row for the selected Path, then one section with the Select, Draw and Edit Points mode buttons
and the mode's hint. Draw, the mode the tool opens in, adds a key list under its hint: Shift,
"Straight segment to the next point", and Option (Alt off macOS), "Snap the segment's angle to
15°", each key in a keycap. With no Path selected, the layer row says "Click a Path to select
it." in Select, "Click the Canvas to start a Path." in Draw and "Click a Path to edit its
points." in Edit Points, with the Layer actions disabled. While a Path is drawn, its line runs on
to the pointer in the tool's Path style, each point shows as a square, and "Click to close"
shows by the first point while the pointer is on it. A finished Path goes into the Group new
Stamps go into, as one Undo step, and is selected. The Path style sections (issue 1206) follow
the modes: in Select and Edit Points the selected Paths', with the Closed switch; in Draw
(issue 1208) the style for the next Path, without the Closed switch, as a Path is closed by
clicking its first point. Draw's sections are no Undo step, the preview draws in them, pattern
and all, and the next Path starts from the style of the one just finished. A Path selected with
the Select tool shows an Edit Points button, "Or double-click the Path." under it, which switches
to the Path tool in Edit Points.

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
- **A selected Path, or several** (issue 1206): the header with the Layer actions, the "Style"
  heading, the style gallery and Customize Style (Pattern, Width, Color), then a content-width
  rule and the "Closed (joins the last point to the first)" switch. Paths from different
  presets show "Mixed presets" under the heading, as the Shore preset row does.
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
- A setting with no presets and one thing to set up, like the Map panel's Grid tab
  (`properties/map/grid.rs`, issue 1184), starts with a checkbox that turns it on ("Show Grid")
  and lists its fields straight under it, with no heading and no Customize dropdown. The first
  tick adds the setting in its defaults; unticking hides it and keeps its values, and the fields
  stay on show so it can be set up while hidden. A point that has a natural home ("Origin") sits
  beside a button that puts it back there ("Center"), and reads 0, 0 there.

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
- In node-edit mode a Lake's or River's nodes are small squares. A Path's points are circles,
  or diamonds where the segment to the point is straight, over the Path as drawn (no outline
  over it). Selected nodes are filled with the select color (issue 1207).

### Responsive and collapse

- The window is at least `MIN_WINDOW` (1024 × 640 pt).
- When the window is too narrow for both Panels, a Panel collapses to its rail. Clicking the
  rail opens the Panel over the Canvas (`app/frame.rs` `show_overlays`); Properties opens as a
  floating inspector at the top right. A click outside closes it.
- A Panel the user collapsed stays collapsed; the user's choice wins over the automatic one.
