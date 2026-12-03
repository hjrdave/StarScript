# Shore gradients are shaded fills between rings

Status: proposed (amends the drawing of the Inner shade in ADR 0002 and of the Outer glow in ADR 0016). Issue #859.

## Context

The Inner shade and the Outer glow were drawn as bands: a stroke along each ring of the ring store (6 for the shade, 10 for the glow), each a flat colour fainter than the last. At a small width the bands blend into a gradient. At a wide one (up to `MAX_REACH`, 500), and more so zoomed in, each band shows as a step. The issue asks for gradients with no visible steps at any width, zoom and in export, without slowing the editor, and for a Falloff setting from linear to soft.

Things tried before this decision, and why they failed:

- **More bands.** Each band is a ring the worker must grow; the step only gets smaller, and it doubles the cost.
- **Bands that fade across their width** (each stroke carrying an alpha at its edges, neighbours overlapping and blending in the fragment shader). The rings drift from their nominal distance by up to about 2% of it (the simplification tolerance of chained offsets), so two neighbours' edges don't meet and seams show. Exact blending of overlapping neighbours fixed the seams on smooth coasts. But wide strokes fold over themselves at sharp turns of a rough coast, and where rings merge or vanish (straits between parts of one Landmass, holes) a band's neighbour is missing, so a band that draws only its share under-covers and dark blotches show.

## Decision

The gradient is a **fill between neighbouring rings, its strength interpolated between them**, not a stroke along each ring.

- A new paint, `Paint::Shaded(FillRule)`, fills a path whose points each carry one attribute (lyon's path attributes), the strength from 0 to 1. The tessellator interpolates it at the vertices it adds, and the vertex colour is the shape's colour times the strength. The GPU interpolates across each triangle, so the gradient is smooth by construction, at every zoom and in export. No shader changes.
- For each ring and the next (the glow outward, the shade inward), one group fills the region between them: both rings as subpaths of one path, even-odd, each ring's points at its strength. Neighbouring fills share their ring exactly, so there are no seams, whatever the rings' drift.
- **Delaunay edge flips.** lyon's sweep makes long thin triangles along the strip, whose corners lie on one ring far apart, and the strength interpolated across them shows as streaks. After tessellating a shaded fill, its interior edges are flipped until the mesh is Delaunay (same outline, same region), which makes the triangles span the strip. The flips use a half-edge twin array built once by sorting, with a bounded number of flips.
- **Rounded coast.** The fade starts not at the coast itself but at the coast rounded by one gap (the distance between rings): for the glow, offset out then back in by a gap (a closing, filling the narrow inlets); for the shade, in then back out (an opening, dropping the narrow points and spits). That smooth ring, not the rough coast with all its Roughness detail, is the first ring of the gradient, so its triangles don't crowd. What the rounding leaves out is filled at full strength: the glow's closed coast is filled beneath the land (so its inlets glow at full strength), and the shade's opened-out land is a "beyond" group (a clear fill of the opened ring first, then the land's fill paths, drawn once per sample) at full strength. The rings carry this as a `RingKey { distance, back }`; a plain ring has a `back` of 0. The ring store grows the plain rings and offsets back from them, on the worker as before.
- **Rivers** keep their bands along the banks: a River's narrow course would vanish when opened, and its mouth stays open. Their strengths now follow the Falloff too.
- **Falloff.** `ShoreShading::falloff` and `ShoreGlow::falloff`, from 0 (linear) to 1 (soft). `starscript_core::falloff_strength(falloff, t)` gives the strength at `t` of the way out: with `n = 1 + 2·falloff` and `ease = max(0, (falloff − 0.25) / 0.75)`, it is `(1 − t)^n · (1 + n·ease·t)`. At 0 it is linear, the shade's old look; at 0.25 (`CLASSIC_GLOW_FALLOFF`) it is `(1 − t)^1.5`, the glow's old look; at 1 it is `(1 − t)³(1 + 3t)`, slow at the coast and reaching its far edge flat. It never rises. Shown in the Shore tab beside each width, as a percentage.
- **File format 1.26.** Each falloff is `#[serde(default)]` to its old look (0 for the shade, 0.25 for the glow) and left out of the file at that value, so older files read and look as before, and files that don't change it stay as they were. `ShoreStyle::problem` refuses a falloff outside 0 to 1, and a changed falloff no longer matches its preset.

## Considered options

- **A distance field** (render the coast's distance to a texture, shade by it in a shader). It is the exact answer, but needs a texture per Object per zoom, sized to its reach, rebuilt on every edit, and tiled for export: a new subsystem. Rejected for this issue; it remains the route if the ring approach falls short.
- **Feathered bands with exact blending.** See Context: seams fixed, but folds on rough coasts and under-cover where rings merge.
- **A depth test** so the nearest band wins. A depth range per group doesn't fit merged and cached meshes.

## Consequences

- Smooth, monotone gradients at any width up to `MAX_REACH`; the Outer glow still stops at other land, since it is still drawn beneath every fill of the Layer (ADR 0002, 0016).
- Cost per edited Object (measured, release, M1 Pro, one 2000-point Landmass with Roughness, best of five; machine shared, so rough): ring growth is about as before (the plain rings plus one offset back each for the rounded coast); tessellating the Shore effects takes about 25 ms (shade only) and 60 ms (Soft glow) against 15 and 14 ms, mostly the edge flips. Meshes are cached per Object and meshed on a thread per core, so this cost lands only when an Object changes, and an edit's total is about the same as before because the rings dominate.
- Golden images with a shade or glow change: they must be rewritten on a software GPU (lavapipe) and looked at. A new golden test, `wide_shore_gradients_have_no_steps`, checks a 250-wide glow and a 160-wide shade at falloff 1 at zoom 1 and 3 (steepest step at most 4 levels, no dip), and keeps `smooth_shore_gradients` as its golden image when one exists.
- **Follow-up (#860)** makes a wide, soft shade and glow the Landmass default and adds a Gradient preset. It needs only to set `width` and `falloff` on `ShoreShading` and `ShoreGlow`; `falloff_strength` is the one place the curve is defined.
