# Paths are smoothed lines with a stored Path style

Status: accepted. Issue #1142.

## Context

Maps need roads, trails, sea routes and borders, as Wonderdraft's Path tool draws them: click
points, and the line is smoothed into a natural curve between them, drawn solid, dashed, dotted
or doubled. None of the existing Object kinds fits. A River (ADR 0012) is filled water with a
width at each point and a generated outline; a Path is a line of one width with no outline.

## Decision

A **Path** is its own Object kind (`ObjectKind::Path`, stored as `kind` `path`).

- **It stores only its points and its style.** `Path` holds its points in order, `closed` (the
  last point joins the first, for borders), and its **Path style**. Each point may be
  `straight`: the segment that ends at it is a straight line instead of a curve (Shift in
  Wonderdraft). Nothing generated is stored.
- **The line is generated with the River's smoothing.** `Path::line` runs the centripetal
  Catmull-Rom curve from `river.rs` through every point, so it never loops or overshoots, and
  passes through each point exactly. Straight segments stay straight, and a closed Path wraps its
  neighbours around. There are no bends from noise: a Path goes where it was placed.
- **The Path style is stored with each Path**, not named and shared as Label styles are
  (ADR 0006). It has a pattern (`solid`, `dashed`, `dotted`, `double`), a width and a color.
  Named presets (Road, Trail, Sea Route, Border) are built into core like the Shore presets, and
  the style keeps the name of the preset last picked (`preset`), as a Shore style does. Textured
  strokes wait until there are textures.
- **Core decides the pattern, render draws it.** `PathStyle::spans` gives the stretches along a
  line of a given length that are drawn (dashes four widths long with two-width gaps; dots one
  width long with gaps of one and a half), and `PathStyle::strokes` gives the lines drawn side
  by side (two thin ones for `double`). Render, export and picking then agree on one pattern.
- **Commands.** `CreatePath`, `SetPath` (every field at once, so points and `closed`) and
  `SetPathStyle` (one style for many Paths) compile to an `Op::Insert` or a
  `Property::Path` set (ADR 0004); `Delete` removes a Path like any Object. Duplicate and paste
  move its points. `Translate`, `Transform`, the node Commands and region edits do not take a
  Path yet; the Path tool will decide how a Path is moved and edited on the Canvas.
- **Geometry for the tool**, tested in core: `snap_angle` turns a segment to the nearest step of
  degrees (Alt in Wonderdraft), and `paths_in_box` picks the unlocked Paths whose drawn line
  (widened by half the stroke) passes through a box, as box select picks what it meets.
- **File format 1.36.** A Path's row holds it in `props` and has no `geometry` blob. Older apps
  refuse the `path` kind, as they would any unknown Object kind.

## Considered options

- **A River with a flag for "drawn as a line":** rejected. A River's widths, meander, seed, fill
  and Shore style mean nothing to a Path, and every River rule (water, Clip, scatter) would need
  an exception.
- **Named Path styles shared across the Map, like Label styles:** rejected for now. The issue
  asks for presets like the other presets in core; a Map-level style table can be added later
  without changing how a Path stores its own style.
- **Dash patterns computed in `render`:** rejected, for the reason ADR 0012 gives for River
  outlines: export and picking would need a copy that could disagree with the screen.

## Consequences

- A Path has no outline: `ObjectKind::geometry` is `None`, so Roughness, Shore styles, Clip and
  scatter ignore it, and the outline pick index does not find it. Box select uses
  `paths_in_box`.
- Render and the desktop app do not draw or create Paths yet; they show one in the Layers panel
  with the River icon until the Path tool brings its own.
