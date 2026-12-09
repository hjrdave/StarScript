# Design standards

General rules for StarScript Desktop's UI. Each rule records a decision made in an issue, so a later change doesn't undo it. A feature's own spec, such as `presets.md` or the folders beside this file, adds to these rules and doesn't override them. The visual handoff is `ui-handoff/HANDOFF.md`.

When an issue settles a general rule, add it here.

## Panel headers

A panel header's icon and title are never tinted by state or mode. They are always `text_primary`. State goes in the mode chip at the header's right edge (`shell::mode_chip`): gold for a mode, danger for an erase mode. `shell::icon_header` takes no tint, so a header can't break this rule (issue 976).

## Sections

A tool's own controls (its modes, the hint under them and its brush settings) form one bordered section with no heading. A tabbed group, the tabs and their contents, forms one bordered section, so there is no rule between the tabs and what they show (`prop_widgets::segmented_tabs` with `rule_below` off). The Land Brush panel has two rules below its header: none inside the brush section, one between it and the Fill / Shore section (issue 977).

## Headings inside a section

A heading inside a section, such as "Fill", "Roughness" or "Shore style" on a Landmass's tabs, is a plain label with no rule under it (`prop_widgets::plain_section`). The label is the divider, and about 12 pt of space separates one group from the next (issue 977).

## Fill Color

A Fill's Color lives in its finish's "Customize <finish>" dropdown, above the finish's own settings, not at the top of the Fill tab. A Flat fill's dropdown holds only the Color (issue 977).

## Spelling

UI text uses US English, and so do docs, doc comments and code identifiers, for one spelling everywhere (issue 978):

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

"Artboard" is one word in all UI text (issue 972).

## Canvas overlays

The tool dock and the zoom control share a vertical center line. The zoom control stays fixed, `ZOOM_BAR_BOTTOM_OFFSET` above the Canvas's bottom edge. The dock is anchored by its center on the zoom control's center line, so it moves to match whatever their heights (issue 974).
