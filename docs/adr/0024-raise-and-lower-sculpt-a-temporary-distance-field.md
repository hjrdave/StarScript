# Raise and Lower sculpt a temporary distance field and store polygons

Status: accepted (builds on ADR 0002 and ADR 0004). Issue #931.

## Context

Paint and Erase add or remove a brush's whole footprint at once. Mapmakers coming from Wonderdraft also expect its Raise and Lower Landmass tools: soft brushes that build land up or wear it down a little with each pass, so islands grow, straits bridge and coasts push out or wear away gradually, with natural, irregular edges. Wonderdraft does this on a raster height map: land is wherever the height is above sea level. StarScript stores Coastlines as polygons (ADR 0002), and Clip, picking, Roughness and node editing all work on those polygons.

## Decision

Raise and Lower are Land Brush modes (`LandMode::Raise`, `LandMode::Lower`; Alt switches between them). `land::Sculpt` in `crates/core` does the work. For each stroke:

- **Field.** Around the stroke it samples a grid of the signed distance to the stored Coastlines of the Landmasses it may change: the selected ones, or with none selected, every Landmass directly in the active Group. The value is positive on land and negative on water. It is capped at ± a quarter of the brush radius, so open sea and deep land both count as "full" (see the amendment below). The grid spacing is a sixteenth of the radius, but never under a screen pixel. The grid is sampled in tiles of 32 × 32 the first time a dab reaches them, so a stroke only samples the area it has touched, and the live preview never resamples what it already has. The distance is measured to the Coastlines simplified to a quarter of the grid spacing, and their edges are indexed by row of tiles. The field needs no finer detail, and a densely drawn coast would otherwise make each sample check thousands of edges.
- **Dabs.** A dab goes down at the first point and then about every quarter radius along the path. Each adds `strength × falloff(d / radius) × (1 + irregularity × noise)` to the field, or subtracts it for Lower, with `falloff(t) = (1 − t²)²`. Each dab is divided by the sum of the falloffs of the dabs that one pass lays past a point, so one pass at Strength s moves the field by s × radius along the brush's centre line. A single click is too little to make land on open water, while one pass at the default 40% Strength makes a strip of land and more passes widen it into an island. Because the falloff reaches zero at the radius, land never grows past the brush's footprint, however many passes there are. Passes within one stroke add up.
- **Noise.** Irregularity's noise is fractal value noise (three octaves, about a brush wide and finer). It is fixed in Canvas space and seeded by the Map's Roughness seed, so it is deterministic, and passes in later strokes deepen the same bays. At 0 the result is one smooth shape; higher values give bays, headlands and specks.
- **Contour.** Marching squares trace the field's zero contour over the touched samples. Samples no dab reached count as outside, so every ring closes. The outline is then simplified (RDP, half of `simplify_tolerance`). The level is shifted by a little more than sampling and simplification can move it, so the coast the stroke left alone stays inside the old outline. The Raise region overlaps the Landmass it adds to, as a Paint region does, and has the other Landmasses' land taken away. Slivers under four grid cells are dropped.
- **Commit.** The region goes through `land::brush_command`, so Raise follows the Paint rules: merge into the selected Landmass, or the one under the stroke's start, or create a new Landmass on open water. Lower follows the Erase rules: cut from the selected Landmasses, or every Landmass in the active Group that the stroke touches; a Landmass can end up in several parts or with holes. That makes one Command and one Undo step (ADR 0004), and locked targets make it fail and say why. The live preview plans the same Command each time the stroke grows and shows it through `land::preview_area`, as Paint's preview does.

Nothing raster is stored: the field exists only during the stroke, and the Map keeps polygons (ADR 0002). Across strokes the outline carries the result, so passing again keeps building. The Roughness origin (ADR 0002 amendment) and `keep_coast` keep the edit local: only edges inside the stroke's area change, so the rest of the coast keeps its rough detail. Making that hold here fixed a gap that Paint had too. Where a new vertex meets a straight run of old vertices, the boolean dropped that run, and the whole straight stretch re-rolled. Those dropped vertices now come back.

Raise and Lower each keep a Size, Strength (5–100%, default 40%) and Irregularity (0–100%, default 50%) in `BrushSettings`, outside Commands (ADR 0020). Size starts at 128, like Wonderdraft's.

## Known difference from Wonderdraft

A polygon doesn't remember how high the land inside it is. The field is capped at a quarter of the radius, so deep inside a continent Lower always takes about the same number of passes to break through: one, at the default Strength. Wonderdraft's height map gets deeper with each Raise, and more Lower passes are needed to undo it.

## Amendment: a shallower field (issue #937)

The field was first capped at ± the whole brush radius. At the default 40% Strength that took about three passes in one drag before any land appeared on open water. At the default zoom one pass near a coast moved it by only a few screen pixels. Tried in the app, one drag or a click did nothing at all, and Raise and Lower looked broken.

The cap is now a quarter of the radius (`FIELD_DEPTH`). One pass at the default Strength over open water makes land, and one pass of Lower cuts through land narrower than the brush. A click is still too little to make land. Passes still add up, and land still never grows past the brush's footprint, because the falloff, not the cap, sets where the dabs stop.

## Considered options

- **Storing a height map per Landmass.** Rejected: it breaks ADR 0002. Clip, picking, export and node editing would need either the raster or a polygon traced from it on every change, and the two could disagree.
- **Offsetting the Coastline's points outward or inward** under the brush. Rejected: moving points can't bridge two coasts, split a Landmass or make an island from open water. All three need the topology to change, which a field and a contour give for free.

## Consequences

- Raise and Lower add no new kind of Map content and no new Command; files gain only the two settings in `brush_settings`.
- A stroke's cost grows with the area it touches, not with the Map. Sampling is linear in the edges near each tile. The contour, boolean and preview run each time the stroke grows, as Paint's preview does.
