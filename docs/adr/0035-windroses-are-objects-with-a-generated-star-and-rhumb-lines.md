# Windroses are Objects with a generated star and rhumb lines

Status: accepted

Fantasy maps often carry a compass rose with lines radiating across the sea, like Wonderdraft's Windrose tool. A **Windrose** is its own Object kind (`ObjectKind::Windrose`, `kind` `windrose` in the Map file) that stores only its settings: a `center`, a `rotation` in degrees clockwise from north (up the Map), a `size` from the center to a long point's tip, a number of `points` (4, 8, 16 or 32), a `rose` style, and its `rhumb_lines`. The star and the lines are generated from those settings, never stored.

## The rose

`rose` is either `star`, the generated star with a `light` and a `dark` color, or `asset`, an Asset drawn like a Stamp, centered on the Windrose, turned by its rotation and scaled so its larger side spans twice the size.

`Windrose::star` (in `windrose.rs`) gives each point as two triangles, `[center, tip, side]`: the light half on the point's left as seen from the center, the dark half on its right. Points come in tiers: the four cardinal points are as long as the size, the four between them 0.7 of it, the eight between those 0.5, and the sixteen between those 0.35. A point's sides reach a quarter of its length out, halfway in angle to the next point of its tier or longer, so a 4-point star's sides meet. Shorter tiers come first, so drawing the triangles in order puts the long points on top.

## Rhumb lines

`rhumb_lines` holds whether they are `shown`, a `count` (`None` draws one per point of the star), a `length` (`None` runs them to the edge of the Canvas), and their `color`, `thickness`, `opacity` and `pattern` (`solid` or `dashed`, the Path patterns of ADR 0033).

`Windrose::rhumb_segments(canvas, view)` returns the drawn stretches on the Canvas and inside `view`: the Canvas again for export, or the part on screen. Each line starts at the center, evenly spaced from the rotation. Without a length a line is made long enough to cross the whole Canvas in any direction, then clipped to the Canvas and the view, so a center near a corner or outside the Canvas still gives lines that reach its edge, and a view zoomed out past the Canvas shows none beyond it. Lines from a center on the Canvas edge that point away from it are dropped. Dashes come from `PathStyle::spans` and are measured from the center before clipping; as the length depends only on the Canvas, they stay put whatever view is asked for.

## Rules

- **The settings are the Windrose.** `CreateWindrose` and `SetWindrose` carry every setting at once, as `CreateRiver` and `SetRiver` do; `Delete` removes a Windrose as it does any Object. All three are undoable through `History`.
- **No outline.** A Windrose has no geometry: `Translate`, `Transform`, the brushes and Roughness refuse it, as they refuse a Grid. Duplicate and paste move its center by the offset.
- **Rhumb line opacity is separate.** It multiplies the Object's opacity, as a Grid's line opacity does.
- **File format 1.38.** A Windrose's row holds its settings in `props` and has no `geometry` blob. Settings out of range (a point count other than 4, 8, 16 or 32, a size outside `MIN_WINDROSE_SIZE` to `MAX_WINDROSE_SIZE`, more than `MAX_RHUMB_LINES` lines, a dotted or double pattern, non-finite values) make the file damaged. Older apps refuse the `windrose` kind, as they would any unknown Object kind.

## Considered options

- **A Stamp with rhumb lines added:** rejected. A Stamp has no lines to clip or dash, and the generated star needs no Asset at all.
- **Storing the star and line geometry:** rejected for the same reason as a Grid's lines (ADR 0032): it would go stale on every settings change and grow the file with nothing that can't be regenerated.
- **Rhumb lines as separate Path Objects:** rejected. They would not follow the rose when it moves or turns, and the edge of the Canvas is not a point a Path can store.

## Consequences

- Render, export and the desktop Windrose tool and panel come in later issues. Until then a Windrose shows in the Layers panel and does not draw.
