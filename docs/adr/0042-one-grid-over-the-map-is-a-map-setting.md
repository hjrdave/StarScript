# One Grid over the Map is a Map setting

Status: accepted (supersedes 0032)

ADR 0032 made a Grid an Object, so a Map could hold several, each with its own area, Stacking
order, visibility and Lock. The design for the Grid's UI went the other way: one Grid, set in a
Grid tab of the Map panel, with no Layer, since everything about it is edited in that tab and a
Layer row adds nothing. Wonderdraft's Grid is the same: one map-wide setting with a choice of
drawing over or under its symbols (`docs/research/discovery/wonderdraft-grid.md`). As an Object,
the Grid could also be moved, duplicated, pasted or put on an Artboard, none of which is wanted.

## Decision

- **`Map.grid: Option<Grid>`**, beside the Frame (ADR 0041) and the Reference image (ADR 0030).
  A Map has one Grid or none, and it covers the whole Map: the `area` of ADR 0032 is gone. It is
  not an Object or a Layer: it can't be locked, duplicated, pasted or moved to an Artboard.
- **One Command.** `SetGrid { grid: Option<Box<Grid>> }` sets, changes or removes it, as one
  undoable Op (`Op::SetGrid`, whose inverse puts the old Grid back). Its Undo label is "Change
  Grid" or "Remove Grid". A Grid out of range (a cell size outside `MIN_GRID_CELL_SIZE` to
  `MAX_GRID_CELL_SIZE`, a thickness of 0 or above `MAX_GRID_THICKNESS`, an opacity outside 0 to
  1, or an origin or rotation that isn't finite) is refused with `InvalidGrid`.
- **Shown.** `shown` hides the Grid but keeps its settings, for the tab's Show Grid checkbox.
  Hiding it is a `SetGrid` with `shown` off, so it is undoable too.
- **Draws.** `draws` (`GridDraws`) says where it sits in the Stacking order: `over_everything`
  (above Labels), `under_labels` (the default) or `under_stamps` (above land and water). It always
  draws under the Frame. Wonderdraft's "water only" choice is left out.
- **The origin defaults to the Canvas's center.** `Grid::centered_on(canvas)` is the default Grid
  with its origin there, for a Map that turns the Grid on. The origin is stored, so it stays put
  when the Canvas is resized.
- **The geometry stays as ADR 0032 has it.** `Grid::lines(view)` gives the segments inside
  `view`, and `cell_at`, `cell_center`, `cell_vertices`, `nearest_center` and `nearest_vertex` are
  the lookups snapping will use, in the Grid's lattice space.
- **File format 1.43.** The Grid is the `grid` key in the Map file's meta table, as JSON; no key
  means no Grid. A Grid out of range makes the file damaged. The `grid` Object kind of 1.34 is
  gone, with no migration: there are no users yet.

## Drawing (#1183)

- **Draws is a place in the Stacking order.** Render draws the Grid as one group just under the
  first Label (`under_labels`), just under the first Stamp or Label (`under_stamps`), or after
  every Object (`over_everything`), always under the Frame. On a Map whose Groups put land, then
  Stamps, then Labels, as new Maps do, that is above land and water and under the Stamps or
  Labels. Where the Stacking order mixes them, the first Stamp or Label decides.
- **Lines near the view.** `MapScene::set_view` gives the Canvas area on screen. The editor builds
  lines only for a window around it, and builds them again once the view leaves it. Past 250,000
  cells in that window, cells only a few pixels across, it draws no lines. Export draws every
  line, splitting what core refuses into quarters.

## Considered options

- **Keep the Grid an Object (ADR 0032):** rejected, for the reasons above. A hex Grid over a
  region and a square one over a town is the case it served; no one has asked for it.
- **A visibility flag outside the Grid:** rejected. Keeping `shown` on the Grid means removing
  and hiding are different edits, and the settings survive hiding without a second field on the
  Map.

## Consequences

- Render draws the Grid at its `draws` place in the Stacking order (#1183), and the desktop Map
  panel gets a Grid tab (#1184).
- The Grid doesn't show in the Layers panel, and Object code (paste, Duplicate, the Layers
  panel's names and icons) no longer handles it.
