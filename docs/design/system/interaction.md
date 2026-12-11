# Interaction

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
