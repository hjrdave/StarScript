# Wonderdraft: Windrose
status: answered (Wonderdraft 1.1.8 has no Windrose tool; compass roses are Symbols)
observed with: Wonderdraft 1.1.8 (macOS), new unsaved "Tabula Rasa" map, 1920 × 1080, Adventure theme, 2026-12-18

Operated with background computer use. Screenshots were inspected live, not saved.

## Main finding

This build of Wonderdraft has **no Windrose tool and no generated rhumb lines.** I looked
through every mode's tools (Water, Land, Paths, Symbols, Regions, Labels, Overlay), the
hamburger Menu and the Export dialog. A compass rose is an ordinary **Symbol** from a set called
"Compass Roses", placed, moved and erased like any other Symbol. Rhumb lines would have to be
drawn by hand with the Path tool, which has no rhumb option. ADR 0035 mentions "Wonderdraft's
Windrose tool"; that tool isn't in 1.1.8 (a later version or a mod may add it, but I didn't
see it).

## Questions

1. How do you get to it? → Symbols mode → Place Symbol tool (top icon) → in the right panel,
   **Set** dropdown → "Compass Roses". The palette then shows the roses. No dedicated tool,
   panel or shortcut.
2. Controls, styles, points, colors, size, rotation → Roses are **art assets**: 14 fixed
   images in the "Compass Roses" set (a 16-point ring rose, plain 4-point crosses, crossed
   arrows with N/E/S/W letters, a medallion, crosshair-like line roses, and others). The point
   count is whatever the art has. The controls are the generic Symbol ones: Symbol Scale
   (slider, default 100, the maximum), Custom Colors (three swatches plus a reset arrow, only
   for "paintable" art), and under Advanced: Mirror Symbol, Shuffle Symbols (checkboxes),
   Symbol Rotation (slider with number box and reset arrow, default 0), Outline Width (color
   swatch + slider, default 0).
3. Rhumb lines → **None generated.** No count, color, thickness, dash, length or to-edge
   control anywhere. Some rose images contain short straight lines as part of the art, but
   these are fixed-size pictures, not lines to the Map edge. The Path tool (Color, Width,
   Roughness, Draw Over Symbols, 10 line Styles incl. dotted and dashed) is the only way to
   draw a rhumb line, one line at a time.
4. Place, move, rotate, resize, edit, delete, several? → Click on the canvas to place (a
   ghost of the selected rose follows the cursor first). **Several per Map**: three were
   placed. Move: Symbols → Select tool, click the rose (a thin rectangle shows its bounds), drag
   it. Resize after placing: Select panel "Override Scale" number + "Override" button. Rotate:
   only the Symbol Rotation setting before placing (no rotate handle on a selected rose).
   Delete: the Symbols eraser tool (Delete and Backspace did nothing in the background test).
   There is no panel for editing an existing rose's style: you swap it by placing another.
5. Stacking → As a Symbol: above land and above a Grid set to "Below Symbols", below a Grid
   set to "Default", and below Labels. The Select panel's Layer list (+5 … Default … -5) sets
   its order among Symbols. With no rhumb lines there's no "lines over land" behavior; a
   hand-drawn Path has a "Draw Over Symbols" switch.
6. Undo → Placing and moving a rose are each one undo step (Undo after a move put the rose
   back where it was).

## Behavior

### Symbols mode, Place Symbol tool, Set = Compass Roses
Right panel, top strip: three tab icons (sparkle = Theme, sliders = tool settings (active),
stacked layers). Then one column:

1. **Symbol Scale**, with a small lock icon next to the label: slider + number box (100).
2. **Custom Colors**: three color swatches in a row and a reset arrow.
3. **› Advanced**: collapsible header, closed by default. Open, it shows:
   Mirror Symbol (checkbox), Shuffle Symbols (checkbox), Symbol Rotation (slider + number +
   reset), Outline Width (swatch + slider + number).
4. **Set**: label and dropdown on one row ("Compass Roses"). The dropdown is a long list of
   art sets; "Compass Roses" and "Pirates Roses Sample" are the rose sets.
5. **Search**: label and text field on one row.
6. **Symbols Palette**: a grid of thumbnails, four per row (14 roses → 4 rows).

### Placing
- With a rose selected in the palette, a full-size semi-transparent ghost follows the cursor
  over the canvas and the panel. A click places it centered on the cursor.
- Placed roses at Symbol Scale 100 were about 90 to 160 screen px across at 100% view zoom,
  depending on the art.

### Selecting and moving (Symbols → Select tool, the arrow)
- Panel: **Filter** list (All, Symbols, Trees, Mountains, each a checkable row), then
  **Override Scale** (number box + "Override" button) and a disabled **Merge** button.
- After clicking a rose: a thin cyan bounding rectangle, and the panel adds a **Layer** list
  (+5, +4, +3, +2, +1, Default (highlighted), -1 … -5). A paintable rose also gets Custom
  Colors.
- Dragging a selected rose shows it tinted at the new spot while dragging; letting go moves
  it. Undo returns it.

## Edge cases
- Symbol Scale's default (100) is at the slider's right end, so you can only shrink a rose
  while placing. Override Scale on a selected rose takes a typed factor (default 1).
- One placement click seems to have made two stacked roses (dragging the top one showed a
  second underneath). This is probably my background input sending the click twice, not app
  behavior.
- No rotation handle; rotating a placed rose wasn't found.

## Inferred (not observed)
- Wonderdraft treats a compass rose as decoration only: no map-level north and nothing tied to
  the rose. Users who want rhumb lines either use rose art that already has lines or draw
  Paths by hand.

## For StarScript
- decided since (2026-12-18): Windroses stay Objects, placed and edited with a new
  Cartography dock tool that also places Scale bars (#1185, #1186, #1187).
- maps to: **Windrose** (Object, ADR 0035), **Rhumb line**, Stamp, Asset, Path style,
  Stacking order, History.
- same / different today:
  - StarScript's Windrose (generated 4/8/16/32-point star or an Asset, rotation, size, and
    generated Rhumb lines that run to the Canvas edge, solid or dashed) is **more than
    Wonderdraft has**. There's no Wonderdraft panel to copy for the star or the lines, so the
    UI has to be designed fresh.
  - Wonderdraft's flow matches StarScript's Stamp flow: choose art from a palette, click to
    place, select tool to move, layer order among symbols. The `rose: asset` case can reuse
    the Stamp palette for picking the art.
- UI ideas (from the behavior, not the art):
  - A Windrose tool: click on the canvas to place with the last-used settings and a ghost
    preview under the cursor (as Wonderdraft's Symbol placement does), then a panel to edit
    the selected Windrose.
  - Panel groups: **Rose** (Style: Star / Asset; Points 4/8/16/32; Size; Rotation; Light and
    Dark colors, or an Asset picker), and **Rhumb lines** (Show; Count with "one per point";
    Length with "to edge"; Color; Thickness; Opacity; Pattern solid/dashed).
  - Canvas handles that Wonderdraft lacks: drag to move the center, a rotate handle, and a
    size handle on a long point's tip.
- suggested acceptance checks:
  - Several Windroses can sit on one Map, each selectable, movable and deletable.
  - Placing, moving and every setting change is one undo step each (Wonderdraft undoes place
    and move).
  - A Windrose draws above Landmasses; Labels draw above it by default.
  - Rhumb lines reach the Canvas edge from a center anywhere on the Map, and follow the rose
    when it moves or turns.
