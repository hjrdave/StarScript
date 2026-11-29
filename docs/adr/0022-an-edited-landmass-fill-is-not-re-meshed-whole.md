# An edited Landmass's fill is not re-meshed whole

Status: accepted (builds on ADR 0009, ADR 0019 and ADR 0021). Issue #696. Accepted by the owner on 2026-11-28: option C.

## Context

The Land Eraser is the editing script furthest over the 16.6 ms budget at p95 (#245). #722, #724 and #726 cut its input stage and the re-mesh of its outline stroke. Measured with `--frame-time --script erase` on an M1 Pro (Metal), release build with `--features profiling`, times in ms at p50 unless marked:

| | frame p50 | frame p95 | input | tessellation | upload | draw |
| --- | --- | --- | --- | --- | --- | --- |
| issue #696 (master `d278b10`) | 38.4–39.5 | 45.8–46.0 | 14.7–15.1 | 13.7–13.9 | 2.5–2.6 | 4.7–5.1 |
| with #722, #724 and #726 | 24.7–25.1 | 31.1–32.6 | 1.6 | 11.7–11.9 | 3.2 | 5.4–6.0 |

Each erase frame cuts a small hole into a Landmass whose coast has 50k vertices. Timed per group with temporary instrumentation in `mesh_group`, the tessellation that is left is:

| what | ms per frame |
| --- | --- |
| the Landmass's fill, re-meshed whole | **5.5** |
| the Shore's shading and ripple rings, about ten small strokes | about 3 |
| copying the coast's kept outline mesh (#724) and stroking the new hole | about 3 |

The fill is the largest part. It is one lyon fill of each polygon part, holes included (`VectorGroup::fill(polygon_path(polygon), …, FillRule::EvenOdd)` in `scene.rs`). lyon's fill tessellator sweeps the whole part, so a hole of a few hundred vertices costs as much as re-meshing the 50k-vertex coast. The same whole-part re-mesh is most of the tessellation in other edits: `paint` (9.2), `drag-landmass` (10.8) and the roughness sliders (10.5) in #696's first table.

Facts any option has to keep:
- **4x MSAA, and the stencil buffer is already used** (ADR 0009). It holds the Clip mask (`CLIP_INSIDE`) and the paint-once marks that keep overlapping stroke triangles from blending twice (`StencilUse` in `canvas.rs`).
- **Merged draws** (ADR 0019): neighbouring groups in a page share one draw. Anything that needs its own passes per Landmass splits those draws.
- **Fill style** (ADR 0015): grain, mottle and texture are computed in the fragment shader from Canvas position, so they don't depend on how the fill is cut into triangles.
- **Export** (ADR 0007) draws the same meshes tile by tile and waits for the tessellation cache (`wait_until_ready`), so it must get the exact fill.

## Options

### A. Cut the fill into tiles

Each polygon part's fill is split along a fixed Canvas grid, say 1,024 units. Each tile's piece becomes its own shape in the one fill group. #724's per-shape reuse then keeps the mesh of every tile whose piece didn't change, and only the tiles the stroke touches are tessellated again.

- **Exact** at every frame: no lag and no preview shape.
- **Costs** a rectangle clip of the outline into tiles on every build. That is linear in the vertex count, cheaper than lyon's sweep but not free. Each tile piece's path must also be compared with the last one, which is linear in its size. Neither has been measured.
- **Adds** vertices along tile edges, and more shapes per fill. Tile pieces meet on identical grid coordinates, so MSAA shows no seams. The fill style is positional, so there are no visible joins.
- **Helps** every edit that changes part of a large outline: erase, paint, the Land brush. It doesn't help a drag (`drag-landmass`), because every tile moves.

### B. Stencil-and-cover fill

A fill is drawn in two passes. First, a fan of triangles per ring inverts the stencil, which needs no sweep and is linear in the vertex count. Second, a cover quad paints where the stencil was set. Each ring's fan is independent, so a hole changing re-meshes only that hole's fan.

- **No tessellation** of fills at all. The per-ring fans could reuse #724's per-shape reuse directly.
- **Conflicts with how the stencil is used now:** the Clip and paint-once marks would have to share bits with fill parity, or the fill would need its own stencil attachment.
- **Splits merged draws** (ADR 0019): each Landmass needs its own stencil and cover passes.
- **Costs** fill rate. Fans of long, thin triangles over the whole part overdraw heavily at full scale.
- Export would have to draw the same way. This is close to replacing ADR 0009's pipeline.

### C. Draw the previous fill until the new one is ready

During a gesture, an edited Landmass keeps drawing its previous fill mesh while the new one is tessellated on a thread, using the background build `TessellationCache` already has. When the new mesh lands, the next frame uses it. The outline, holes and Shore keep updating every frame.

- **The smallest change**, and no geometry work. Today a not-ready Object is left out of the frame. It would instead keep its last meshes, but only for an Object that already has them.
- **Shows the fill a frame or two late:** for that long, a freshly erased hole shows its new outline while the old fill still covers it.
- **Helps every edit** whose tessellation is the fill: erase, paint, Land brush, drag, the roughness sliders. Expected erase tessellation: about 6 ms instead of about 12, with frame p95 around 26 ms. That is still over budget, and it is an estimate, not a measurement.
- Export and a frame drawn after the gesture still wait for the exact mesh, as they do now.

### D. Leave the fill as it is

Erase stays at about 25 ms p50 and 32 ms p95, about 1.9× over budget.

## Recommendation

**C first, then A if the lag shows.** C is small, reuses machinery that exists, and helps all the editing scripts, not just the eraser. It is also easy to take back. A is the exact answer for strokes that change part of a large outline, but its clip cost is unmeasured, so it should be prototyped and measured before it is chosen. B changes the pipeline that ADR 0009 settled, and costs more than it saves at this size.

Neither C nor A alone brings erase within budget. The Shore rings (about 3 ms) and the outline copy (about 3 ms, which shared per-shape meshes could remove without an ADR) come next.

## Decision

**C.** During a gesture, an edited Landmass that already has meshes keeps drawing its previous fill while the new one is tessellated in the background. The new fill appears in the first frame after it is ready. Export, and any frame not drawn mid-gesture, still waits for the exact meshes. A stays open as the next step if the late fill shows, and it should be prototyped and measured first.
