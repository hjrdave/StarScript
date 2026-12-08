# Lakes are noise fields cut into stored outlines

Status: accepted (builds on ADR 0002, ADR 0004 and ADR 0020; supersedes in part ADR 0016). Issue #947.

## Context

The Lake Brush painted round strokes: a click made a circle, a drag a sausage. Wonderdraft's water brush makes natural lakes: lobed shores, narrow arms and a few droplets of water beside the main body, each click a different lake. Its lakes are also drawn flat and pale, with a thin outline and a soft brown shadow on the land around them, where StarScript's default Lake (issue 753) was a deep blue that lightened toward its shore.

## Decision

### The shape

`land::lake_region` in `crates/core` turns a Lake Brush paint stroke into a region. Each point `p` near the stroke gets a value

- `B = 1 − (d / r)²`, where `d` is the distance from `p` to the stroke's polyline and `r` the brush radius;
- `v = B + irregularity × 1.7 × fbm((p − press) / (0.5 r), seed, detail + 1 octaves) × min(1, 0.3 + (1 − B))`.

Water is where `v` is above zero. `fbm` is value noise with a quintic fade, lacunarity 2 and gain 0.48, normalised by the square root of the sum of its amplitudes, so it stays about in −1 to 1. The last factor keeps only 30% of the noise on the centreline, rising to all of it toward the rim, so the noise shapes the shore but never holes the middle of a stroke. Nothing is water further than two radii from the stroke.

- **One field per stroke.** A drag paints one bigger Lake: the whole stroke shares one field, with its noise anchored at the press point, not a stamp of separate noisy dabs. Wonderdraft lays a dab per step instead. The owner chose one field so a drag reads as one lake, not a chain of blobs.
- **The contour.** Marching squares trace the zero contour on a grid anchored at the press point, about a thirty-second of the radius per cell, over the stroke's bounds grown by two radii. The cells grow on a long drag so one stroke samples at most 250,000 grid nodes. Saddles are resolved by the cell's centre value. The rings are simplified to the stroke's tolerance, holes are dropped, so a Lake is all water, and specks under 0.4% of the brush's disc are dropped.
- **Droplets.** Noise peaks past the rim give small separate parts. They are parts of the same Lake (one MultiPolygon), so a stroke makes one `CreateLake` or `AddRegion` and one Undo step (ADR 0004).
- **Anchored at the press.** Because the grid and the noise are measured from the press point, a click with a given seed makes the same Lake wherever it lands.
- **Irregularity 0** gives exactly `brush_region`, the round stroke the brush painted before.

### Stored as an outline, with no seed

The result is an ordinary Lake outline (ADR 0002): every node can be edited, and Roughness still adds its own detail on top. A Lake keeps no seed and no field. The outline is the record; nothing regenerates it, unlike a River (ADR 0012).

### Settings and the seed

`BrushSettings` (ADR 0020) gains the Lake Brush's `water_irregularity` (0 to 1, default 1), `water_detail` (octaves above the first, 1 to 3, default 2) and `water_seed`, the seed the next stroke uses. A new Map starts from a fixed seed. The seed is taken when a stroke starts, so the live preview and the commit agree, and `roll_lake_seed` moves to the next one only after a paint stroke's Command commits: Escape, Erase and a refused Command leave it, so the next click is the Lake the cursor showed. The next seed depends only on the last, so it is the same on every machine. Like the other brush settings, they are left out of the file at their defaults and read as the defaults when missing, so the format doesn't change.

The Properties panel's Brush section shows Size, Irregularity (as a percentage) and Detail in Paint mode, and only Size in Erase mode.

### The cursor previews the next Lake

In Paint mode, with no stroke in progress, the cursor is the Lake the next click makes: `lake_region` of a single point with the current radius, tolerance and seed, drawn translated to the pointer. It is cached until the size, zoom, Irregularity, Detail or seed changes. Erase and the Land Brush keep the round ring.

### Which Lake a stroke paints into

A paint stroke merges into the selected Lake only if its region overlaps it (the last selected, if several). Otherwise it follows the rule for no Selection: it merges into the topmost Lake under the stroke's start, or makes a new Lake. So painting away from the selected Lake makes another Lake, and a stroke that starts in an unselected Lake adds to that one. Before, a stroke always merged into the selected Lake, even far from it, which made one Lake of scattered parts.

Erase stays the round `brush_region` and keeps its rule: cut from the selected Lakes, or every Lake the stroke touches.

### The flat look

- **New default.** `ShoreStyle::lake_default()` is flat: a thin grey-green outline (1.1, `#687a74`), a narrow dark shade just inside it (2.5 wide, falloff 0.8), no ripples, and a soft brown glow (12 wide, `#967046` at 42%, falloff 0.8). `Lake::DEFAULT_FILL` is a pale grey-teal, `#abc4bf`, slightly see-through so the paper's grain shows faintly.
- **Deep.** The look from issue 753 is kept as the preset "Deep" (`ShoreStyle::lake_deep()`), made for Lakes filled with `Lake::DEEP_FILL`. Picking it changes only the Shore style, not any Lake's fill. Lake presets are Default, Deep and Classic.
- **New Lakes take the Map's Lake fill.** `MapDefaults::lake_fill` is the fill of a Lake created without one, as `land_fill` is for Landmasses. New Maps and the Parchment template start with `DEFAULT_FILL`.
- **Old files.** A Map whose file has no Lake default reads with `lake_deep()`, a Lake with no fill with `DEEP_FILL`, and a Map with no `lake_fill` with `DEEP_FILL`, so existing Maps look as they did and a Lake painted in one matches the Lakes already there. The templates that keep the Deep Lake shore (Flat Colour, Still Waters) keep the deep fill too.
- **Lakes glow on the land.** A Lake draws its glow outward from its shore, over the land around it and beneath its own fill, without filling the closed coast (it would show through the translucent fill). The Properties panel offers a Lake's Shore the Outer glow group; water lines and wave marks stay Landmass only.
- **Rivers.** A River still shares the Lakes' default Shore style (ADR 0012), so in a new Map it gets the flat outline and shade, but it draws no glow, and its fill stays `DEEP_FILL`. The owner chose this over a separate River default.

## Considered options

- **A dab per step along a drag, like Wonderdraft.** Rejected by the owner: a drag should paint one lake.
- **Storing the seed and regenerating the outline**, as a River does. Rejected: the outline would stop being editable, and nothing else about a Lake depends on how it was painted.
- **Keeping holes** as islands in the Lake. Rejected: noise valleys inside a stroke would leave pinholes of land, and an island is better made as a Landmass painted on the Lake.

## Consequences

- One stroke's cost is bounded twice: the grid has at most 250,000 nodes, and the centreline's segments visit at most 3,000,000 nodes in all, since each segment visits every node within reach of it and a stroke scribbling over a small area would otherwise cost its length times the area. Past that budget the grid's cells grow (to an eighth of a radius), then the centreline is spaced wider. A click and ordinary strokes stay under both and are sampled at full detail. The preview and the cursor run the same function.
- Lakes in new Maps look different from old ones. The Deep preset switches a Map's Lake shore; the fill of each Lake is its own.
- Clipping a Lake to the land it is painted on is out of scope here; it is issue #948 (ADR 0027).
- Golden images that draw the new Lake look need a software GPU to compare (see `AGENTS.md`).
