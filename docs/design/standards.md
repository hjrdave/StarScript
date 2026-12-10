# Design standards

General rules for StarScript Desktop's UI. The specs components are built from, starting with Panels, are in [`design-system.md`](design-system.md); this file keeps the one-off decisions. Each rule records a decision made in an issue, so a later change doesn't undo it. A feature's own spec, such as `presets.md` or the folders beside this file, adds to these rules and doesn't override them. The visual handoff is `ui-handoff/HANDOFF.md`.

When an issue settles a general rule, add it here.

## Panels

Panel headers, sections and the headings inside a section are specified in the Panel spec in [`design-system.md`](design-system.md#panels) (issues 976, 977, 995).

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
