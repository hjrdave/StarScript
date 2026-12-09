# Raise and Lower sculpt a temporary distance field and store polygons

Status: accepted (builds on ADR 0002 and ADR 0004). Issue #931. Amended by issues #937 and #975.

## Context

Paint and Erase add or remove a brush's whole footprint at once. Mapmakers coming from Wonderdraft also expect its Raise and Lower Landmass tools: soft brushes that build land up or wear it down a little with each pass, so islands grow, straits bridge and coasts push out or wear away gradually, with natural, irregular edges. Wonderdraft does this on a raster height map: land is wherever the height is above sea level. StarScript stores Coastlines as polygons (ADR 0002), and Clip, picking, Roughness and node editing all work on those polygons.

## Decision

Raise and Lower are Land Brush modes (`LandMode::Raise`, `LandMode::Lower`; Alt switches between them). `land::Sculpt` in `crates/core` does the work. For each stroke:

- **Field.** Around the stroke it samples a grid of the signed distance to the stored Coastlines of the Landmasses it may change: the selected ones, or with none selected, every Landmass directly in the active Group. The value is positive on land and negative on water. It is capped at ± a quarter of the brush radius, so open sea and deep land both count as "full" (see the amendments below; issue #975 replaced the cap). The grid spacing is a sixteenth of the radius, but never under a screen pixel. The grid is sampled in tiles of 32 × 32 the first time a dab reaches them, so a stroke only samples the area it has touched, and the live preview never resamples what it already has. The distance is measured to the Coastlines simplified to a quarter of the grid spacing, and their edges are indexed by row of tiles. The field needs no finer detail, and a densely drawn coast would otherwise make each sample check thousands of edges.
- **Dabs.** A dab goes down at the first point and then about every quarter radius along the path. Each adds `strength × falloff(d / radius) × (1 + irregularity × noise)` to the field, or subtracts it for Lower, with `falloff(t) = (1 − t²)²`. Each dab is divided by the sum of the falloffs of the dabs that one pass lays past a point, so one pass at Strength s moves the field by s × radius along the brush's centre line. A single click is too little to make land on open water, while one pass at the default 40% Strength makes a strip of land and more passes widen it into an island. Because the falloff reaches zero at the radius, land never grows past the brush's footprint, however many passes there are. Passes within one stroke add up. (Superseded by the #975 amendment: dabs are no longer divided by the pass sum, are half a radius apart, and a click makes land.)
- **Noise.** Irregularity's noise is fractal value noise (three octaves, about a brush wide and finer). It is fixed in Canvas space and seeded by the Map's Roughness seed, so it is deterministic, and passes in later strokes deepen the same bays. At 0 the result is one smooth shape; higher values give bays, headlands and specks. (Superseded in part by the #975 amendment: the noise now warps the falloff instead of scaling the dab, and specks come from the scatter mask.)
- **Contour.** Marching squares trace the field's zero contour over the touched samples. Samples no dab reached count as outside, so every ring closes. The outline is then simplified (RDP, half of `simplify_tolerance`). The level is shifted by a little more than sampling and simplification can move it, so the coast the stroke left alone stays inside the old outline. The Raise region overlaps the Landmass it adds to, as a Paint region does, and has the other Landmasses' land taken away. Slivers under four grid cells are dropped.
- **Commit.** The region goes through `land::brush_command`, so Raise follows the Paint rules: merge into the selected Landmass, or the one under the stroke's start, or create a new Landmass on open water. Lower follows the Erase rules: cut from the selected Landmasses, or every Landmass in the active Group that the stroke touches; a Landmass can end up in several parts or with holes. That makes one Command and one Undo step (ADR 0004), and locked targets make it fail and say why. The live preview plans the same Command each time the stroke grows and shows it through `land::preview_area`, as Paint's preview does.

Nothing raster is stored: the field exists only during the stroke, and the Map keeps polygons (ADR 0002). Across strokes the outline carries the result, so passing again keeps building. The Roughness origin (ADR 0002 amendment) and `keep_coast` keep the edit local: only edges inside the stroke's area change, so the rest of the coast keeps its rough detail. Making that hold here fixed a gap that Paint had too. Where a new vertex meets a straight run of old vertices, the boolean dropped that run, and the whole straight stretch re-rolled. Those dropped vertices now come back.

Raise and Lower each keep a Size, Strength (5–100%, default 40%) and Irregularity (0–100%, default 50%) in `BrushSettings`, outside Commands (ADR 0020). Size starts at 128, like Wonderdraft's.

## Known difference from Wonderdraft

A polygon doesn't remember how high the land inside it is. The field is capped at a quarter of the radius, so deep inside a continent Lower always takes about the same number of passes to break through: one, at the default Strength (until issue #975, below). Wonderdraft's height map gets deeper with each Raise, and more Lower passes are needed to undo it.

Since issue #975 a Lower drag no longer cuts through like Erase: it scatters ponds, as Raise scatters islets, and later passes join them. The cap is now about one click's reach, so the depth still doesn't grow with more Raise. Other differences that remain:

- A single click makes a speck. In Wonderdraft one click shows nothing, and land appears after about three.
- The islets one drag pass leaves are a little larger than Wonderdraft's first-pass specks.
- Wonderdraft has no Strength setting; StarScript keeps one, and its default is set so the counts roughly match.

## Amendment: a shallower field (issue #937)

The field was first capped at ± the whole brush radius. At the default 40% Strength that took about three passes in one drag before any land appeared on open water. At the default zoom one pass near a coast moved it by only a few screen pixels. Tried in the app, one drag or a click did nothing at all, and Raise and Lower looked broken.

The cap is now a quarter of the radius (`FIELD_DEPTH`). One pass at the default Strength over open water makes land, and one pass of Lower cuts through land narrower than the brush. A click is still too little to make land. (Superseded by the #975 amendment: `FIELD_DEPTH` is gone, and a click now makes land.) Passes still add up, and land still never grows past the brush's footprint, because the falloff, not the cap, sets where the dabs stop.

## Amendment: clicks build up, drags scatter (issue #975)

Wonderdraft was watched doing this (`docs/research/discovery/wonderdraft-raise-lower.md`). There, clicks on one spot grow an islet that slows down and stops at about two-thirds of the brush's width. One drag pass leaves separate islets (or pits, for Lower), and later passes join them into a ragged strip. StarScript did neither. A click was too little to make land, as the #937 amendment said, and a pass laid a smooth, even strip. That statement is reversed: a click now makes land, and repeated clicks grow it.

- **Dabs.** A dab adds `(shift + reach) × falloff(t)` to the field, or subtracts it for Lower, with no division by a pass sum (`PASS_SUM` is gone). `reach = strength × CLICK_REACH × radius` with `CLICK_REACH = 0.2`. It is how far one click moves a coast at the brush's centre. `shift` is the contour's level shift, so a dab clears the level by exactly its reach at its centre. Dabs go down about every half radius (`DAB_SPACING = 0.5`), so one pass adds about two clicks' worth along its centre line.
- **Depth.** The field's cap is set so that a click on open water makes a speck: `depth = (shift + reach) × falloff(SPECK_RADIUS²) − shift`, with `SPECK_RADIUS = 0.12` radii. The cap is just under a dab's peak, and the speck is the same size at any Strength. It replaces `FIELD_DEPTH`. For Lower the same holds deep inside land, where a click makes a pond.
- **Clicks stop inside the footprint without a height map.** Each click is its own stroke and Undo step. It samples the signed distance to the coast the last click left, so it moves that coast by up to its whole reach. How far a coast point moves is `(shift + reach) × falloff(t)` less the shift, and that shrinks as the coast moves out from the centre. Growth slows with each click and stops where the dab no longer clears the shift, inside the radius, because the falloff reaches zero there. The polygon is the only thing carried between clicks.
- **Scatter.** Every dab of a stroke after its first is scaled by a scatter mask: fine value noise about a fifth of a radius across (`SCATTER_WAVELENGTH = 0.2`), mapped to `mean + spread × noise` with mean 0.2 and spread 1.4, never under 0.1 (`SCATTER`). Where the mask is high one pass leaves islets (or pits); where it is low it leaves gaps. The floor lets later passes grow into the gaps. A click is a stroke's first dab, so it stays one round dab.
- **Determinism.** The mask is seeded per stroke from the Map's Roughness seed mixed with the field values under the stroke's first dab. The same stroke on the same Map always scatters the same way, and nothing random is stored. A pass over land an earlier pass left starts on a different field, so it scatters differently and fills in the earlier gaps.
- **Irregularity** now warps the falloff instead of scaling the dab: `t' = t × (1 + w × (1 − t))` with `w = irregularity × NOISE_WARP × noise` and `NOISE_WARP = 0.9`. The warp is zero at the centre, so every click reaches the point clicked, and at the radius, so land still never grows past the footprint. It is largest halfway out, where grown coasts stop, so a grown islet's outline is ragged. Irregularity is separate from the scatter: it shapes each coast, and the scatter decides where a drag lays land at all. The noise is still fixed in Canvas space and seeded by the Roughness seed.
- **Lower.** A Lower click reaches 1.3 times as far as a Raise click (`LOWER_REACH`), because Wonderdraft's Lower wears land away faster than its Raise builds it. The dabs of a Lower drag after the first use Raise's reach and the same scatter, so a Lower drag mirrors a Raise drag: it leaves ponds, not a channel cut like Erase.

The defaults are unchanged: Strength 40%, Irregularity 50%, Size 128. At those settings the click and pass counts roughly follow the discovery report. The Strength range is still 5–100%.

## Considered options

- **Storing a height map per Landmass.** Rejected: it breaks ADR 0002. Clip, picking, export and node editing would need either the raster or a polygon traced from it on every change, and the two could disagree.
- **Offsetting the Coastline's points outward or inward** under the brush. Rejected: moving points can't bridge two coasts, split a Landmass or make an island from open water. All three need the topology to change, which a field and a contour give for free.

## Consequences

- Raise and Lower add no new kind of Map content and no new Command; files gain only the two settings in `brush_settings`.
- A stroke's cost grows with the area it touches, not with the Map. Sampling is linear in the edges near each tile. The contour, boolean and preview run each time the stroke grows, as Paint's preview does.
