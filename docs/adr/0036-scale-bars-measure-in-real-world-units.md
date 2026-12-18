# Scale bars measure in real-world units

Status: accepted

A Map needs a bar that shows distance, like Wonderdraft's Scale Creator. A **Scale bar** is its own Object kind (`ObjectKind::ScaleBar`, `kind` `scale_bar` in the Map file) that stores only its settings: a `position` (the middle of its `0` end), a `rotation` in degrees clockwise, a `length` and `unit` in real-world units (100 miles, say), a number of `divisions` and optional `subdivisions` of the first one, a `style` (`blocks`, `ticks` or `double_line`), a `color` and `fill`, a line `thickness`, a `height`, which numbers show (`labels`: `none`, `ends` or `divisions`), whether the unit follows the last number (`show_unit`) and the numbers' `text_size`.

## The length is real-world, not Canvas units

The bar stores `100 mi`, not a length on the Canvas. `ScaleBar::canvas_length(scale)` converts it to the Map's unit (a mile is 1.609344 km, a league 3 miles) and divides by the scale's distance per Canvas unit. So changing the Map's scale changes the drawn length, and the bar always shows true distance. The scale is one Map-wide setting (`map.canvas().scale`; an Artboard's only mirrors it), so a bar on an Artboard measures with it too. A bar in a unit other than the Map's is converted, so a Map measured in miles can carry a bar in kilometres.

`nice_length(max)` gives the longest 1, 2 or 5 times a power of ten at most `max`, and `ScaleBar::fitting(scale, unit, width, position)` uses it for a default bar that fits a Canvas width.

## Core generates the geometry

`ScaleBar::geometry(scale)` lays the bar out in its own frame (`x` along the bar from `0`, `y` across it, centered on `0`), then turns and moves it onto the Map. It returns:

- **blocks** (the `blocks` style only): one per division, with the first split into its subdivisions, alternating between the color (`filled`) and the fill;
- **lines** in the color at the thickness: the outline and division lines for `blocks`; a bottom line with full-height ticks at divisions and half-height subdivision ticks for `ticks`; two lines joined at each division, with subdivision ticks on the top half, for `double_line`;
- **labels**: the text and the middle of its baseline, a quarter of the text size above the bar, such as `0`, `50`, `100 mi`. Numbers have at most two decimals.

Render measures and draws the text; core doesn't know the font's advances, so labels are centered on their point.

## Rules

- **The settings are the Scale bar.** `CreateScaleBar` and `SetScaleBar` carry every setting at once, as `CreateRiver` and `SetRiver` do; `Delete` removes it as it does any Object. All are undoable through `History`. Duplicate and paste move its position by the offset.
- **No outline.** A Scale bar has no geometry: `Translate`, `Transform`, the brushes and Roughness refuse it.
- **File format 1.39.** A Scale bar's row holds its settings in `props` and has no `geometry` blob. Settings out of range (no divisions, a length that is not positive, non-finite values) make the file damaged.

## Considered options

- **Storing the length in Canvas units:** rejected. The bar would show a wrong distance as soon as the Map's scale changed, which is the one thing it must not do.
- **One Map-wide scale bar setting:** rejected, as for the Grid (ADR 0032): Objects already give a position, Stacking order, visibility and Lock, and a Map may want two bars in different units.

## Consequences

- Render and the desktop Scale bar tool and panel come in later issues. Until then a Scale bar shows in the Layers panel and does not draw.
