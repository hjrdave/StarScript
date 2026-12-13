# Label boxes are a Label style setting

Status: accepted

Fantasy maps often set a name in a frame or on a banner. A **Label box** is drawn behind a Label's text: a `shape` (`none`, `rectangle`, `rounded` or `banner`), the `padding` between the text and the box's edge, a `corner_radius` for a rounded box, the size of a banner's `ends`, a `fill` color and `fill_opacity`, and an `outline` color and `outline_width`. All sizes are in Canvas units.

## Stored like the other Label style settings

`LabelStyle` has a `label_box`; its shape is `none` by default, so no Label gets a box until asked. `Label` has an optional `label_box` override that, like the halo, replaces the style's whole box: `None` follows the style, and a box whose shape is `none` hides the style's box for that Label. `Label::resolve` gives the box on `ResolvedLabel`, and baking a style into its Labels (deleting it) and Update Label style move the box as they move the other overrides.

The box is not an Object of its own: it has no position, Layer or Stacking order apart from its Label, and moving, rotating or restyling the Label carries it.

## Core builds the geometry from the text's box

`ResolvedLabel::box_geometry(lines)` takes the measured lines, as `ResolvedLabel::shape` does (ADR 0031), and:

1. places every glyph's box along the Baseline in the Label's frame and takes the box around them;
2. grows it by the padding on every side;
3. builds the rings in that frame: a rectangle, a rectangle with corners of the radius (at most half the box's height or width, 8 segments a corner), or for a banner the rectangle plus two ends: a tail on each side that drops a quarter of the body's height, reaches `ends` past the body and is notched a third of that, and a fold triangle under the body's corner;
4. turns and moves the rings onto the Canvas with the Label's rotation and position.

`LabelBoxGeometry` holds the `body`, the banner's `ends` (each a `tail` and a `fold`) and the outline width. Render draws the ends, then the body, then the text; each ring is filled and stroked.

`LabelShape` (the Label's bounds and picking) carries the box geometry: its bounds include every ring and half the outline width, and a point in the body or an end piece picks the Label.

## Curved Labels

For a Label on an arc or a curve, the box is upright in the Label's frame around the bent text: it holds every glyph but does not bend with the Baseline. Bending a banner along the Baseline is left for later.

## Rules

- **`SetLabelBox`** sets a Label's box override, or with `None` clears it so the Label follows its style; `SetLabelStyle` edits the style's box. Both are undoable through `History`. A box with a negative or non-finite size, or a fill opacity outside 0 to 1, is refused.
- **File format 1.40.** Labels and Label styles are plain JSON, so the box is stored in both with no new table or blob.

## Considered options

- **A box Object grouped with the Label:** rejected. The box's size follows the text, which only the Label knows, and a separate Object could drift from its Label when either moved.
- **Separate overrides per box setting (fill, padding...):** rejected for now. The halo already overrides as a whole, and one override keeps the Label's override list short; a per-setting override can come with the desktop panel if it needs it.

## Consequences

- Render and the desktop Label box controls come in later issues. Until then a Label box is stored and edited but not drawn, and render's text layout still bounds Labels by their text alone.
