# Paint is removed

Status: accepted (supersedes ADR 0017; amends ADR 0020). Issue #945.

## Context

ADR 0017 added colour painting: a Paint tool that laid paint strokes over the Map, clipped to land, with an eraser. The strokes were Map-level vector paths with their own Commands, Ops, drawing pass and `strokes` meta key, and the tool kept a colour, size, softness and opacity per mode in the brush settings (ADR 0020). The owner has no use for it, and it costs code in every crate: a second clipped drawing pass in the Canvas renderer, validation when a Map is built, and a tool with its own settings.

The Land Brush's and the Lake Brush's Paint mode, which paint land and water, are a different feature and stay.

## Decision

- **Paint is gone.** The Paint tool, its **P** shortcut and its settings are removed from the desktop app. `PaintStroke`, the Commands `AddPaintStroke`, `DeletePaintStrokes` and `ClearPaint`, the Ops `InsertStroke` and `RemoveStroke`, the stroke limits, `Map::paint_strokes` and `MapView::strokes` are removed from `crates/core`, and the paint drawing from `crates/render`.
- **Old files still open.** A file's `strokes` meta key (format 1.19 on) is ignored without being validated, so a file whose strokes are damaged still opens. `MapFile::dropped_paint` says whether the key held any strokes, and the desktop app then shows one toast after opening: "This Map had paint, which StarScript no longer supports. It was left out." Leaving the paint out is not an edit, so the Map is not marked unsaved.
- **Saving drops it.** Every save deletes the `strokes` key, so a Map saved with paint loses it on its next save or Save As. Unlike other meta keys this version doesn't write, it is not kept for a newer app: no newer app reads it either.
- **Brush settings.** The Paint tool's `paint_color`, `painting` and `erasing` fields in `brush_settings` (format 1.21 on) are accepted and dropped when a file is read, rather than kept in `Extra` as unknown fields are. The next save writes the brush settings without them.
- **No format change.** The format version stays where it is. Leaving out an optional key is valid for every format from 1.19 on, and an older app opens such a file with no paint.

## Consequences

- An older StarScript that opens a Map saved by this version finds no paint, as for a Map that never had any.
- Paint in a file is lost once the file is saved. The toast tells the user before that happens.
- A Recovery journal written by an older version that holds stroke Ops replays only up to the first of them, as for a torn journal.
