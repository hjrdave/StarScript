# Grids are Objects with generated lines

Status: superseded by [ADR 0042](0042-one-grid-over-the-map-is-a-map-setting.md) (the Grid is one Map setting over the whole Map). The Grid Object it describes is gone; the line geometry and cell lookups remain.

Battle maps and hex crawls need a grid over the Map, like Wonderdraft's Grid tool. A **Grid** is its own Object kind (`ObjectKind::Grid`, `kind` `grid` in the Map file) that stores only its settings: the shape (`square`, `pointy_hex` or `flat_hex`), an `origin`, a `rotation` in degrees clockwise, a `cell_size`, the line `color`, `thickness` and `opacity`, and an optional `area`. Its lines are generated from those settings, never stored.

## How the lines are made

`starscript-core` (`grid.rs`) works in the Grid's lattice space: a Map point is moved by `-origin`, turned by `-rotation`, and for a flat-top hex Grid mirrored across the diagonal, which turns a flat-top hex lattice into a pointy-top one. So one square and one pointy-top hex generator cover all three shapes.

- `cell_size` is the distance between neighbouring cell centers: a square's side, or a hexagon's width across its flat edges. Cell (0, 0) is centered on the origin. Hex cells use axial coordinates (`Cell { col: q, row: r }`).
- `Grid::lines(view)` returns segments clipped to `view` and to the Grid's `area` (the whole Map when `None`), so render can ask for the part on screen and export for the whole Map. Square lines run the full width of the area. Each hex cell draws only its top-left, top-right and right edges, so a shared edge is drawn once.
- An area holding more than `MAX_GRID_CELLS` cells gives `None` rather than lines: the caller should ask for a smaller area, or draw a large export in tiles. Edges on the border between two tiles are then drawn by both.
- `cell_at`, `cell_center`, `cell_vertices`, `nearest_center` and `nearest_vertex` are the lookups snapping will use. The nearest vertex is always a corner of the cell that holds the point.

Unlike a River's outline, the lines use `sin` and `cos` for rotations other than quarter turns. That is fine: nothing else (picking, Clip, scatter) depends on them, so a last-bit difference between platforms changes nothing a user can see.

## Rules

- **The settings are the Grid.** `CreateGrid` and `SetGrid` carry every setting at once, as `CreateRiver` and `SetRiver` do; `Delete` removes a Grid as it does any Object. All three are undoable through `History`.
- **No outline.** A Grid has no geometry: `Translate`, `Transform`, the brushes and Roughness refuse it. Duplicate and paste move its origin and area by the offset.
- **Grid opacity is separate.** A Grid keeps its own line `opacity`, as a Stamp keeps its own, and is also multiplied by the Object's opacity like any Object.
- **File format 1.34.** A Grid's row holds its settings in `props` and has no `geometry` blob. Settings out of range (a cell size below `MIN_GRID_CELL_SIZE`, an empty area, non-finite values) make the file damaged. Older apps refuse the `grid` kind, as they would any unknown Object kind.

## Considered options

- **The Grid as a Map-wide setting, like the background:** rejected. A Map may want several Grids (a hex Grid over the region and a square one over a town), each with its own area, Stacking order, visibility and Lock, which Objects already have.
- **Storing the line geometry:** rejected for the same reason as a River's outline (ADR 0012): it would go stale on every settings change and grow the file with nothing that can't be regenerated.
- **Drawing the Grid in a shader only:** rejected for now. Export and the snapping helpers need the same geometry on the CPU, and a shader can be added later as an optimisation over the same settings.

## Consequences

- Render, export and the desktop Grid tool and panel come in later issues. Until then a Grid shows in the Layers panel and does not draw.
