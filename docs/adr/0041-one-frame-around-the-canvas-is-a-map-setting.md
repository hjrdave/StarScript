# One Frame around the Canvas is a Map setting

Status: accepted (supersedes 0034)

ADR 0034 made a Frame an Object that frames the board it belongs to, so a board could hold
several Frames, each with its own Stacking order and Lock. Using it showed that this was the
wrong shape. A Map has one decorative border, around what is exported: the Canvas. Artboards are
scratch space and are never exported, so they never get one. As an Object, the Frame could be
stacked under Land, hidden among the Layers or moved to an Artboard, none of which is ever wanted,
and every Object Command (Translate, the brushes, paste, Roughness) had to refuse it.

## Decision

- **`Map.frame: Option<Frame>`**, beside the Canvas and the Reference image (ADR 0030). A Map has
  at most one Frame, and it frames the Canvas only. It is not an Object or a Layer: it can't be
  locked, hidden, duplicated or moved to an Artboard. Its band is generated from its settings and
  the Canvas's current rectangle, so it follows "Set as Canvas" and Canvas resizes.
- **One Command.** `SetFrame { frame: Option<Box<Frame>> }` sets or removes it, as one undoable
  Op (`Op::SetFrame`, whose inverse puts the old Frame back). A Frame out of range (a width of 0
  or more than `MAX_FRAME_WIDTH`, an inset below 0 or above it, an opacity outside 0 to 1, or a
  value that isn't a number) is refused with `InvalidFrame`.
- **Ten styles** (`FrameStyle`): Line, Double Line, Checkered, Stepped Corners, Scooped Corners,
  Diamonds, Greek Key, Rope, Waves and Gilded Molding. `Frame::preset(style, canvas)` gives each
  style's defaults, sized to the Canvas. Patterns always fit a whole number of tiles along each
  side, and a tile's length follows the band's width. Gilded Molding works out every shade from
  its one color; Checkered, Diamonds and Rope also use `second_color`.
- **Margin.** `FrameMargin` fills from the Canvas edge to the band's inner edge, under the band,
  following the stepped or scooped corners: the Canvas's water color (the default), a color of its
  own, or none, so the Map shows through. The Frame's opacity fades the band, never the margin.
- **Geometry in core.** `Frame::geometry(&Canvas)` returns the margin and the band as filled
  pieces (nonzero rings of one color each), or `None` when the band doesn't fit the Canvas.
- **Drawn last.** Render draws the margin, then the band, above every Object and Stamp on the
  Canvas, on screen and in exports. Exports cover only the Canvas, so no Artboard shows a Frame.
- **File format 1.42.** The Frame is the `frame` key in the Map file's meta table, as JSON; no
  key means no Frame. A Frame out of range makes the file damaged. The `frame` Object kind of
  1.37 is gone, with no migration: there are no users yet.

## Considered options

- **Keep the Frame an Object (ADR 0034):** rejected, for the reasons above.
- **A Frame on every board:** rejected. Only the Canvas is exported.
- **Two Frames, one inside the other:** left out. The ten styles cover the borders asked for;
  Double Line covers a thick and a thin line.

## Consequences

- The desktop Map panel has a Frame tab after Fills and Shores: a gallery of None and the ten
  styles, then a "Customize <style>" row with Width, Inset, Opacity, Color, Second color (where the
  style uses one) and Margin (`docs/design/presets.md`).
- The Frame doesn't show in the Layers panel, and Object Commands no longer need to refuse it.
