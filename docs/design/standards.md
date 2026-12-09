# Design standards

General rules for StarScript Desktop's UI. Each rule records a decision made in an issue, so a later change doesn't undo it. A feature's own spec, such as `presets.md` or the folders beside this file, adds to these rules and doesn't override them. The visual handoff is `ui-handoff/HANDOFF.md`.

When an issue settles a general rule, add it here.

## Panel headers

A panel header's icon and title are never tinted by state or mode. They are always `text_primary`. State goes in the mode chip at the header's right edge (`shell::mode_chip`): gold for a mode, danger for an erase mode. `shell::icon_header` takes no tint, so a header can't break this rule (issue 976).

## Spelling

"Artboard" is one word in all UI text (issue 972).

## Canvas overlays

The tool dock and the zoom control share a vertical centre line. The zoom control stays fixed, `ZOOM_BAR_BOTTOM_OFFSET` above the Canvas's bottom edge. The dock is anchored by its centre on the zoom control's centre line, so it moves to match whatever their heights (issue 974).
