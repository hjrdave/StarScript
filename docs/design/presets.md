# Presets

Every preset row in the app marks a customized preset and resets it the same way (issue 942). A preset row added later follows these rules and uses the shared widgets in `apps/desktop/src/panels/prop_widgets`.

## The row

A preset row is a set of thumbnails, one per preset, then the "Customize <preset>" row. Its fields show only while that row is open. Clicking the row, or the thumbnail already chosen, opens or closes them. The row remembers for the session whether it is open.

The preset the values came from is ringed in gold. It is the preset last picked, or, for values never picked from one, the preset they look like.

## When the values no longer match the preset

| Mark | Where | Widget |
| --- | --- | --- |
| Pencil | The ringed thumbnail's top-right corner | `prop_widgets::preset_pencil` |
| Reset all | The right end of the "Customize <preset>" row | `prop_widgets::customize_row`, which returns `Customize { open, reset }` |
| Reset section | The right end of each section's heading row inside Customize | `prop_widgets::section_heading` |

- **Pencil.** The gold line icon, alone: no fill, outline, halo or chip behind it. It is painted at 14 pt in a 16 pt box inset 3 pt from the top and right edges of the thumbnail image. It is a marker, not a button. Clicking the thumbnail does what it always does. Assistive tools read it as an image named "Customized".
- **Reset icons.** `Icon::Reset` in a 20 × 20 pt hit area, `text_secondary`, and `text_primary` on a `hover_fill` square when hovered. The Customize row's is named "Reset <preset>", with the tooltip "Reset all of <preset>". A section's is named "Reset <section>", with the tooltip "Reset <section> to <preset>". A click resets with no confirmation, as one Undo step, through a `Command`.
- **When each shows.** Each mark shows only while what it marks or resets differs from the preset. When nothing differs, the pencil and every reset icon are gone.

Take every color from `theme::palette`, so the light theme works.

## What a section is

A section is a group inside Customize with its own heading row: a checkbox group (the Shore style's Outline, Ripples, Inner shade, Outer glow, Water lines and Wave marks) or a group caption (the Background's Water, Texture, Paper, Vignette and Wave marks). A section's reset puts back every value in it, its on/off checkbox included. Fields with no sections, such as Roughness's Amount, Scale and Seed or an Aged fill's mottle, get only the Customize row's reset.

## Several selected objects

- **Same preset.** When every selected Landmass or Lake came from the same preset, it is ringed. The pencil shows if any of them differs from it. The resets put back every member that differs, as one Undo step.
- **Different presets.** When they came from different presets, none is ringed and there is no pencil. The "Preset" caption says "Mixed presets", and the Customize row has no reset. Each section reset puts each member back to its own preset.

## Where it applies

| Preset row | Code |
| --- | --- |
| Map panel: Background templates | `properties/map.rs` (`background_section`) |
| Map panel: Roughness | `properties/map.rs` (`default_roughness`), `roughness_presets.rs` |
| Map panel: Fills tab, Landmass (Flat / Aged) | `properties/map.rs` (`default_fill`), `object_style.rs` (`fill_style`) |
| Map panel: Shores tab, Landmass and Lake | `properties/shore.rs` (`shore_fields`) |
| A Landmass's Fill tab | `properties/object_style.rs` (`fill_style`) |
| A Landmass's or Lake's Shore tab, and several selected | `properties/shore.rs` (`shore_fields`) |
| A Label's Style (issue 1006) | `properties/label.rs` (`label_style_thumbnails`, `label_customize`) |
| Map panel: Frame tab, a gallery with None (issue 1180). None removes the Frame | `properties/map/frame.rs` (`frame_tab`, `frame_fields`) |
| A Scale bar's Style (issue 1196): Blocks, Ticks and Double line; the reset keeps its place, length and numbers | `properties/scale_bar.rs` (`style_tab`) |
| A Windrose's Rose tab: 4, 8, 16 and 32 points, then Customize Rose (issue 1195). A pick gives the star the default colors | `properties/windrose.rs` (`rose_tab`) |
| A Windrose's Rhumb Lines tab: Customize Rhumb Lines alone, with no thumbnails; its reset puts back Pattern, Width, Color and Opacity (issue 1195) | `properties/windrose.rs` (`rhumb_lines_tab`) |
| A Path's Style (issue 1206): Road, Trail, Sea Route and Border, then Customize Style with Pattern, Width and Color. With several Paths selected, a field change sets only that field on each, and a pick or reset gives them all the preset | `properties/path.rs` (`path_style_sections`) |
