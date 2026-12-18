# Wonderdraft: Grid
status: answered (one partial: drag-to-offset seen once, export not run)
observed with: Wonderdraft 1.1.8 (macOS), new unsaved "Tabula Rasa" map, 1920 × 1080, Adventure theme, 2026-12-18

Operated with background computer use (clicks and drags sent to the window without bringing it
to the front). Screenshots were inspected live, not saved. Pixel figures are read off zoomed
captures at 100% view zoom, where 1 map px ≈ 0.418 screen px.

## Questions

1. How do you get to it? → The left mode list has an **Overlay** mode (last entry, below
   Labels). Its tool column holds five icons; the second (a cluster of hexagons) is the Grid
   tool. It opens its own settings in the right panel. No menu entry and no shortcut seen.
2. Controls → Pattern (dropdown: None / Square / Flat Hex / Pointed Hex, default None), Layer
   (dropdown: Default / Below Symbols / Water Only, default Default), Size (slider + number,
   16 to 512, default 128), Line Width (slider + number, 2 to 10, default 4), Color (swatch,
   default black at alpha 127, `#7e000000` ARGB). No rotation, opacity slider, area or
   origin field.
3. One or several? → **One per Map, a map-wide setting.** It is not an Object: it can't be
   selected, moved with the select tool or deleted, and it isn't in any list. You turn it off
   by setting Pattern to **None**. A new Map starts with Pattern None.
4. Position by dragging? → Partly observed. Dragging on the canvas with the Grid tool active
   moved the grid by about the drag distance (once). Later background drags didn't register,
   so this needs re-checking by hand. The grid always covers the whole Map. With no offset,
   lines pass through the **Map center**.
5. Stacking, export and a view toggle → The Layer dropdown sets the stacking: **Default** is
   above land and symbols and below labels; **Below Symbols** is above land and below symbols;
   **Water Only** is masked to water, so no lines show on land. The grid shows in every mode,
   not only Overlay. The eye beside "Overlay" in the mode list hides the grid (and the rest of
   the Overlay group) on screen. Export Options has no grid setting. Whether a hidden or shown
   grid reaches the exported PNG was not observed (it would mean writing a file).
6. Undo → **Grid changes are not undoable.** After changing the grid, Undo stayed disabled.
   With a label as the last undo step, changing the Line Width and pressing Undo removed the
   label and left the grid as it was.
7. Snapping → **None seen.** The Symbols Advanced options (Mirror Symbol, Shuffle Symbols,
   Symbol Rotation, Outline Width), the Path tool and the Label tool have no snap-to-grid
   control.

## Behavior

### Getting there
- Left column, top: mode list Water, Land, Paths, Symbols, Regions, Labels, Overlay. Each row
  has a small eye icon at its left edge that toggles that group's visibility.
- Clicking **Overlay** shows its tools in the icon column below the list, top to bottom:
  Trace Image (stacked sheets icon), **Grid** (hexagon cluster), Frame (picture-in-frame icon),
  Scale bar ("KM" over a bar), Measure (ruler with pen).
- Clicking the hexagon icon fills the right panel with the Grid settings.

### Right panel layout (Grid tool)
Top strip: two tab icons, a sparkle (map Theme settings) and sliders (the tool's settings,
active). A thin rule under them, then one column, every control label above its control:

| Order | Label | Control | Default | Range / options |
| --- | --- | --- | --- | --- |
| 1 | Pattern | Dropdown | None | None, Square, Flat Hex, Pointed Hex |
| 2 | Layer | Dropdown | Default | Default, Below Symbols, Water Only |
| 3 | Size | Slider with number box and up/down arrows at its right | 128 | 16 to 512 (slider ends) |
| 4 | Line Width | Slider with number box | 4 | 2 to 10 |
| 5 | Color | Full-width color swatch (checkerboard shows through alpha) | black, alpha 127 | Pop-up picker: SV square, hue strip, R/G/B/A sliders 0 to 255 with number boxes, hex field, an eyedropper, "+" to save a swatch |

All controls are visible even when Pattern is None. There are no group headers, no
enable checkbox and no buttons. Each change applies live to the canvas.

### Shapes
- **Square:** lines run the full width and height of the Map. Size is the cell side.
- **Flat Hex:** flat-top hexagons in columns. Size is the flat-to-flat height (the row step
  was 70 screen px = 168 map px at Size 168).
- **Pointed Hex:** pointy-top hexagons in rows. Size is the flat-to-flat width (column step =
  Size).
- An offset set by dragging stayed when the pattern changed (a vertical line at the same x
  in Square and Pointed Hex).

### Size and placement
- Square at Size 128 on a 1920 × 1080 Map: vertical lines at 960 ± 128k and horizontal at
  540 ± 128k, so lines pass through the Map center and partial cells are left at every edge.
  At Size 512 the lines are at x 448, 960, 1472.
- After an offset, changing Size kept the offset and scaled the cells around center + offset;
  it did not snap back to the center.

### Stacking (Layer), with land, a ship symbol and a label, red lines at width 10
- **Default:** lines cross land and are drawn **over symbols** (red lines visible across the
  ship's sails). A **label** is drawn **over** the lines.
- **Below Symbols:** lines cross land; the ship hides the lines behind it.
- **Water Only:** no lines on the landmass or its coast; lines elsewhere as before, and
  under symbols.
- Changing Layer sometimes didn't redraw the canvas until another setting changed (a Size
  nudge). This looks like a redraw bug, not something to copy.

### Visibility and other modes
- The grid stays visible while you work in Land, Symbols, Labels and the other modes.
- The eye beside "Overlay" hides it; clicking the eye again brings it back. This is view
  state, not undoable.

## Edge cases
- Size: slider minimum 16, maximum 512. Typing 2000 into the number box didn't apply (the
  background typing may not have reached the field), so whether typed values can pass 512 is
  unknown.
- Line Width: 2 to 10. At 2 and alpha 127 the lines are faint on parchment.
- Color alpha is the only opacity control.
- Undo/Redo never touch the grid, and the asterisk in the title appeared only after land was
  painted. Whether grid changes mark the Map as unsaved was not established.
- Grid settings belong to the Map: a new Map came up with Pattern None and no grid.

## Inferred (not observed)
- The grid is probably a map-level setting saved with the file and drawn as a full-canvas
  overlay pass, with Layer choosing where that pass goes in the draw order (with a land mask
  for Water Only).
- The drag-to-offset probably stores a pixel offset from the Map center that is reduced
  modulo Size.

## For StarScript
- decided since (2026-12-18): the owner chose Wonderdraft's model, one Grid per Map as a Map
  setting with no Layer, edited in a Grid tab of the Map panel (#1182, #1183, #1184). The
  notes below were written against ADR 0032's Object model.
- maps to: **Grid** (Object, ADR 0032), Layer, Stacking order, Object visibility, History.
- same / different today:
  - Shapes match: `square`, `flat_hex`, `pointy_hex`; StarScript's `cell_size` = Wonderdraft
    Size (flat-to-flat for hex). Same meaning.
  - StarScript makes the Grid an **Object** (several per Map, each with an area, rotation,
    origin, Lock, visibility and undo). Wonderdraft has one map-wide grid with no rotation, no
    area, no undo, and Layer instead of a Stacking order position. ADR 0032 rejected the
    map-wide model on purpose, so expect the UI to differ.
  - Wonderdraft's Layer presets map onto StarScript's Stacking order: Default ≈ the Grid
    above Stamps and below Labels; Below Symbols ≈ below Stamps; Water Only has no StarScript
    match yet (a mask to water).
  - Wonderdraft has separate Line Width and color alpha; StarScript has `thickness`,
    `color` and a separate `opacity`, so an alpha channel in the color picker would double up.
- UI ideas taken from what the behavior needs, not from Wonderdraft's art:
  - A Grid tool where the first click or a "Add Grid" button creates a whole-Map Grid, and a
    panel with Shape, Cell size, Thickness, Color, Opacity, Rotation and Area.
  - Dragging on the canvas with the Grid tool moves the origin (Wonderdraft does this).
  - "Turn off" = hide or delete the Grid Object; there is no Pattern None.
- suggested acceptance checks:
  - A new Map has no Grid; adding one with defaults covers the whole Map with lines through
    the Map center (or the chosen origin).
  - Switching Square / Flat Hex / Pointy Hex keeps cell size and origin.
  - Cell size 16 to 512 at least (Wonderdraft's range); thickness 2 to 10 map px at least.
  - Hex cell size is measured flat to flat.
  - The Grid draws above Landmasses; its Stacking order decides whether Stamps cover it;
    Labels draw above it by default.
  - Unlike Wonderdraft, every Grid change is one undo step.
  - The Grid keeps showing while other tools are active.
