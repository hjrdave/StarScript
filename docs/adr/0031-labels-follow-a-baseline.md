# Labels follow a Baseline

Status: accepted. Issue #1143.

## Context

A Label could already bend each line along a circular arc (`arch`, a Label style setting since
format 1.4). Wonderdraft and other map tools also set text along a drawn curve, such as a river or
a mountain range. Render, picking and the desktop tools need one answer for where each glyph of
such a Label goes.

## Decision

- **A Baseline is what each line follows.** `Baseline` in `starscript-core` is `Straight`, `Arc
  { bend }` or `Curve { points }`. It is not a new stored field of its own: a Label's Baseline is
  its `curve` if it has one, else its resolved `arch` if that is not 0, else straight
  (`ResolvedLabel::baseline`). The arc keeps meaning what `arch` already draws, so it stays a style
  setting a Label can override.
- **The curve is stored in the Label, in the Label's frame.** `Label::curve` (format 1.33) holds
  points relative to the Label's `position`, before its `rotation`, so moving or rotating the Label
  carries its curve. It is the Label's own, never a style setting, and wins over `arch`. The curve
  is a polyline through the points; a tool that wants a smooth curve stores it finely sampled.
- **Core places glyphs; the caller measures them.** Core doesn't shape text, so
  `Baseline::place` and `ResolvedLabel::place_line` take each glyph's advance (and, for bounds and
  picking, each line's offset, top and bottom as `TextLine`) and return each glyph's middle and
  rotation. Render's text layout supplies the measurements. A line's offset is how far its
  baseline lies below the first line's, so the first line's is 0: that is what puts its text on
  the curve itself.
- **Alignment on a curve.** Left starts the text at the curve's first point, Center centers it on
  the curve's length, Right ends it at the last point. Each further line sits its baseline offset
  away across the curve, below the text.
- **Text longer than the curve runs on past its ends** in straight lines along the first and
  last segments. No glyph is squeezed, dropped or wrapped, so a short curve still shows the whole
  name, and lengthening the curve never reflows it.
- **Bounds and picking follow the glyphs.** `ResolvedLabel::shape` gives one quad per glyph along
  the Baseline; `LabelShape::bounds` and `LabelShape::contains` use those, not the straight text
  box, so the empty middle of a curved Label is not part of it. These are built in core but not
  wired in yet: Labels are still picked and bounded by render's text layout
  (`crates/render/src/text/layout.rs`), which ignores the curve.
- **`SetLabelBaseline` changes it** as one undoable Command. A straight line or arc that matches
  the style's arch clears the override; a straight line on an arched style overrides `arch` to 0.

## Considered options

- **A stored `baseline` enum on the Label:** rejected, as its arc would duplicate `arch` and need
  rules for which wins.
- **Squeezing or clipping text that is longer than the curve:** rejected. Squeezing changes the
  letter size the style sets, and clipping hides part of the name.
- **Curve points in Canvas coordinates:** rejected; every move and rotation would have to rewrite
  them.

## Consequences

- Render and the desktop app don't draw or edit curves yet; that comes in later issues. Until
  then a Label with a curve draws with its arch, and is picked and bounded by its straight text
  box in render's text layout, not by `ResolvedLabel::shape`.
