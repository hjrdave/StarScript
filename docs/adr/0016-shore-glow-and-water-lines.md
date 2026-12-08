# A Shore style can have an outer glow and short water lines

Status: accepted; superseded in part by ADR 0025 (Lakes now draw a glow). Issue #604 asks for a Shore style like the soft one Wonderdraft has: a thin dark outline, a pale tinted glow over the water and short horizontal lines beside the coast. ADR 0002 gives a Shore style an outline, ripples and inner shading, none of which draws that. This record adds two effects to the Shore style instead of a second kind of style, so the existing settings, the Map-wide defaults and the per-Object overrides all keep working.

## Decision

- **`ShoreStyle.glow`** is a `ShoreGlow { width, color }`: a tinted glow that fades outward from the coast over the water. A width of 0 draws nothing. The colour's alpha is the strength at the coast.
- **`ShoreStyle.lines`** is a `ShoreLines { spacing, length, width, color }`: rows of short horizontal lines on the water. Each row crosses the land and puts one line out from each side of every stretch of land it crosses. A length of 0 draws nothing.
  - Rows sit `spacing` apart, starting half a gap in from the bottom of the outline, so the lines move with the land.
  - Lines are long where the coast runs up and down and short or none where it runs along, which is the look in the reference.
  - A line stops short of other land. Where two coasts face each other across less than twice the length of water, each takes half, so lines never double up.
  - Only exteriors count. A hole in a Landmass is a Lake, which has its own coast.
  - The geometry is `land::shore_lines` in `crates/core`. It is pure, so it is tested without a GPU.
- **`ShoreStyle::soft_glow()`** is a preset with the look in the reference: a thin dark outline, no ripples, a little inner shade, a 26 unit glow and 44 unit lines. The Shore style fields in the Properties panel and the Map panel's Shores tab have an "Outer glow" and a "Water lines" group and a "Soft glow" button that applies the preset.
- **File format.** Both fields are left out of the file while they are at their off values, and a Shore style without them draws neither. This only adds optional fields, so it is a **minor** format change (format 1.14). Existing Maps look the same, and an older app keeps the fields it does not read (`extra`). The existing defaults and `plain()` have both off.
- **Drawing.** Both are drawn by `crates/render` with the ripples, beneath every fill of the Layer, so they never cover land. The glow is bands along rings grown outward from the coast, each fainter than the last, using the same ring store as ripples and inner shading (ADR 0002). A stroke cannot fade along its length, so each water line is drawn in three stretches, each fainter than the one before. Both count as Shore effects, which a frame drawn mid-gesture skips.
- **Only Landmasses draw the glow and the lines.** A Lake or River with a glow set does not draw it: a glow out from a lake would sit on land, and lines beside a river make no sense. The settings are still stored and shown, because Lakes share the Shore style editor.
- Validation lives in `ShoreStyle::problem`: a glow width from 0 to 500, a line length from 0 to 500, a line spacing from 1 to 500 and a line width from 0 to 50. The spacing limit and a cap of 4000 rows bound the geometry.

## Consequences

- A tall outline with fine spacing makes many short strokes, three per stretch. The row cap keeps it bounded, but check it against the benches on a big Map.
- The glow adds ten bands per Landmass that has one, each a closed ring stroke. Rings are computed on the worker like the others, so a glow does not block editing.
- Golden images do not cover the glow or the lines yet, because there is no GPU in the cloud session. Render one on a machine with a GPU, compare it by eye, then add a golden image.
- The grainy fill the reference also shows is a separate setting (ADR 0015).

## Addendum: hand-drawn water lines (issue #618)

`ShoreLines` gets three optional fields so the lines can look hand drawn, like the Wonderdraft reference. The Soft glow preset is unchanged, and no new preset or wave marks are added here.

- **`taper`** (0 to 1): how much each line thins from the coast to its far end. 0 is an even stroke, 1 tapers to a point.
- **`variation`** (0 to 1): how uneven the lines are in gaps, length and weight. At 1, up to 40% of the lines are left out, and the rest are up to 70% shorter and 60% lighter by different amounts. 0 keeps every line whole.
- **`seed`**: picks which lines are uneven and how. What happens to a line depends only on the seed and the line's position on the Canvas (rounded to a tenth of a unit), never on the viewport or tile, so Canvas, export and tiled export agree (ADR 0007). The geometry is `land::hand_drawn` in `crates/core`.
- **File format.** All three are left out of the file at 0, and a file without them reads as 0, so existing Maps look the same. Optional fields only, so a **minor** bump (format 1.16). `ShoreStyle::problem` requires taper and variation from 0 to 1.
- **Drawing.** With both at 0 the lines are strokes as before. Otherwise each stretch of the fade is one fill of thin quads (thickest at the coast), since a stroke cannot taper.
- **Properties.** The "Water lines" group has Taper and Variation (as percentages) and Seed.
- The golden image for this look is not added yet; it needs a software GPU.

## Addendum: wave marks and the Hand drawn preset (issue #619)

- **`ShoreStyle.waves`** is a `ShoreWaves { density, size, color, seed }`: small wavy marks scattered over the open water beyond the water lines. `density` is marks per 10,000 square Canvas units of water (0 to 50, 0 draws nothing) and `size` is the length of a mark (1 to 100).
- **Placement.** `land::wave_marks` in `crates/core` puts one candidate in each cell of a grid fixed to the Canvas, jittered by `seed`, so a mark depends only on the seed and its place, never on the viewport or tile (ADR 0007). A mark is kept only in open water: at least the water line length plus its own size from the coast, and at most six sizes further out. Anything inside an exterior is dropped (a hole counts as land here). At most 4000 marks and about 40000 cells, so the geometry is bounded.
- **Drawing.** One stroke per Landmass, beneath the ripples and every fill of the Layer, so marks never cover land. It is a Shore effect, so a frame drawn mid-gesture skips it. Lakes and Rivers do not draw wave marks, like the glow and water lines.
- **Hand drawn preset.** `ShoreStyle::hand_drawn()`: a 3 unit dark outline, no ripples, no shading, no glow, thick tapered uneven water lines, and wave marks off (density 0, with a matching dark colour for when they are turned on). It is listed after Soft glow, for Landmasses only. Soft glow is unchanged.
- **File format.** `waves` is left out of the file while it equals the default (density 0), and a file without it reads as the default, so existing Maps look the same. Optional field only, so a **minor** bump (format 1.17). `ShoreStyle::problem` checks the ranges above.
- **Properties.** A "Wave marks" group has Density, Size, Seed and a colour.
- The golden image `hand_drawn_shore.png` is not committed yet: it needs a software GPU. The test compares to it once the file exists.

## Addendum: hand-drawn lines fade smoothly (issue #636)

The owner decided that the three-step fade made hand-drawn lines look like thorns up close. Only lines with a taper or variation change; plain lines (Default and Soft glow) keep the three stroked stretches of `LINE_FADE`.

- **Drawing.** A hand-drawn line is filled in 12 slices (`HAND_SLICES` in `crates/render/src/scene.rs`). One fill has one colour, so the ink steps once per slice, by at most about a tenth, which reads as one continuous fade at 200%. Each slice's edges follow the width curve at several points, so the width has no steps at all.
- **Curves.** The width stays near full off the coast and then thins: `1 - taper × t²` of the line's width, with `t` from 0 at the coast to 1 at the far end. The ink goes from full at the coast to 15% at the tip: `1 - 0.85 × t^1.6`.
- **Hand drawn preset.** Its water lines are retuned for the smooth strokes: width 6, length 40, spacing 10 (rows stay apart at 1.5 widths), taper 0.9. Colour, variation, outline and wave marks are unchanged. There is no Wonderdraft reference; the owner judges the look from screenshots on the PR.
- The golden image `hand_drawn_shore.png` still needs a software GPU and is still not committed.

## Addendum: Hand drawn looks like pen hatching (issue #861)

The owner supplied a Wonderdraft reference for the hand-drawn coast: a thin dark outline and many thin, short hatching strokes close together, very uneven in length, with a faint teal tint on the water side and a warm shade on the land side.

- **`length_spread`** (0 to 1) on `ShoreLines`: how far the lines' lengths spread below `length`. `variation` alone can only cut a line to 30% of its length, evenly spread, which can't give short hatching. With a spread, the most a line can lose grows from what `variation` allows towards 90% (a tenth of `length` is left), and the draw is bent towards short (`1 - (1 - u)^(1 + spread)`), so most lines are short and a few stay long. The gaps and weights are unchanged, and at 0 every length is exactly what it was, so lines without it draw as before. It works without `variation` too.
- **File format.** Left out of the file at 0, and a file without it reads as 0. Optional field only, so a **minor** bump (format 1.25). `ShoreStyle::problem` requires it from 0 to 1.
- **Drawing.** A length spread above 0 draws the lines as hand drawn (filled slices), like taper and variation.
- **Properties.** The "Water lines" group has Spread (as a percentage) beside Vary; Seed moves to its own row.
- **Hand drawn preset.** Outline 1.25 wide, dark brown-black. Water lines: spacing 3, length 40, width 1, dark ink at 88% opacity, taper 0.8, variation 0.4, length spread 0.95, seed 1, so lines run from about 5 units to 40, half of them under about 14. Glow 9 wide, teal at 50%. Inner shade 16 wide, warm tan-brown. No ripples; wave marks stay off with their matching colour and size. Values were picked by rendering against the default water and a sepia water. Old Maps that picked Hand drawn change look, with no migration.

## Amendment: smooth gradients (issue #859)

The glow is no longer bands: ADR 0023 draws it, and the Inner shade, as fills between its rings with the strength interpolated across each, fading from the coast closed by one gap, with a Falloff setting (format 1.26).

## Amendment: two Landmass presets, Inked by default (issue #916)

The Landmass Shore presets are cut to **Waves** (the former Classic, renamed) and **Inked**, and new Maps start with Inked as their Landmass default (`ShoreStyle::landmass_default()`, with `preset` set to "Inked"). The starter template follows it. Lake presets don't change.

- **Dropped.** Default, Gradient, Soft glow and Hand drawn are no longer presets, and `soft_glow()` and `hand_drawn()` are gone. The file format doesn't change: a Map that used one draws the same, and its Preset row shows "Custom, from <name>" or Custom.
- **Gradient.** The Landmass default from issue #860 is kept as `ShoreStyle::landmass_gradient()`, the fallback when a file has no Landmass default, so old files look the same.
- **Renamed.** A Landmass style saved with `preset: "Classic"` reads as Waves (`ShoreStyle::last_preset`), so an edited one shows "Custom, from Waves" and Reset to preset gives Waves.
- The golden scenes drawn in the old default pin `landmass_gradient()`, and `hand_drawn_shore` keeps the Hand drawn look as a test fixture, so their images don't change. `inked_shore.png` is not committed yet: it needs a software GPU.

## Addendum: water lines that hug the coast, a banded shade and cloudy land (issue #921)

The owner compared the Inked look with Wonderdraft's default coast. Lines started only where a row crossed the coast, so a gently sloping coast got few and a level one none; the shade was a blur where Wonderdraft's steps; and the Mottled fill was hard-edged blotches. The owner tuned a model of the change in a local render and picked the values below.

- **`hug`** (Canvas units, 0 to `MAX_REACH`) and **`wobble`** (0 to 1) on `ShoreLines`. With `hug` above 0, `land::hugging_lines` draws rows `spacing` apart from `hug` above the outline to `hug` below it. A row inks the water whose stretched distance to land, √((dx / `length`)² + (dy / `hug`)²), is under the row's reach, as if the coast were smeared sideways: a steep coast throws lines out `length`, and a level one gets long lines lying within `hug` of it. The land is measured on sub-rows a tenth of `hug` apart. Ink fades along the line, sideways from the coast, not with the distance off it, so lines along a level coast stay dark; their ends soften where the reach runs out.
- **Unevenness.** `variation` jitters each row's height, lightens and thins rows, and leaves out up to 24% of a row in gaps that move along it, not whole rows, so a level coast is never left bare by an unlucky row. `length_spread` lowers the shortest reach to `1 - 0.9 × spread` of `length`. `wobble` raises and lowers a row's reach along its length with slow noise, which breaks long lines into overlapping strokes. Everything depends only on `seed` and Canvas position (ADR 0007). Holes still count as land, as above.
- **Drawing.** A hugging line is points along its row, each with a width and a strength. Each stretch between two points is a quad, filled with its middle's ink rounded to one of 16 levels (`INK_LEVELS`), one fill per level. `hug` 0 draws the lines as before.
- **`bands`** on `ShoreShading` (0 to 12): the Inner shade fades in that many flat steps, each at the strength of its coast side, instead of the 6 interpolated stretches. 0 is the smooth fade.
- **`cloudy`** on `Mottle`: soft clouds of five-octave noise with no threshold, the darker ones towards the mottle colour and the lightest lifted a little towards cream. Packed into the fourth byte of a fill vertex's `tex` (2; a stroke is 1).
- **File format.** All four are left out of the file when off and read as off when missing, so existing Maps look the same. Optional fields only, so a **minor** bump (format 1.31). `ShoreStyle::problem` checks the ranges.
- **Defaults.** The Inked preset and the starter (Parchment) template: outline 1.7 `#4a4232`; shade 28, `#7d6a50` at 57%, falloff 0.45, 6 bands; glow 45, `#9cc6b6` at 82%, falloff 0.4; lines spacing 8.5, length 47, hug 29.5, width 3.2, taper 0.5, variation 0.75, length spread 0.5, wobble 0.75, `#2e2a20` at 74%. `FillStyle::LANDMASS_DEFAULT` and the template's fill are a cloudy mottle, `#dcb98a`, scale 480, contrast 0.38, with no grain (issue 915). The Aged finish later replaced these fill values (ADR 0015 addendum). The template's land is `#f3d9b0`. Maps that picked Inked before keep their saved style and show "Custom, from Inked".
- **Properties.** Water lines get Hug and Wobble, Inner shade gets Bands, and the mottle fields get a Cloudy checkbox.
- `inked_shore.png` is still not committed, and the `rivers` and `clipped_stamps` scenes draw in the default fill and Shore, so they need checking on a software GPU.

## Superseded in part: Lakes draw a glow (issue #947)

ADR 0025 reverses "Only Landmasses draw the glow" for Lakes. A Lake draws its glow outward from its shore, over the land around it and beneath its own fill, without filling the closed coast; the new Lake default uses it for a soft brown shadow on the land. A Lake's Shore in the Properties panel has the Outer glow group. Rivers still draw no glow, and water lines and wave marks stay Landmass only.
