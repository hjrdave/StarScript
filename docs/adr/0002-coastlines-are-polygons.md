# Coastlines are stored as polygons, with generated Roughness

Status: accepted (amends the Geometry row of ADR 0001)

Landmass and Lake outlines are stored as `f64` polygon rings (outer boundaries and holes), not as kurbo Bézier paths. Every v1 land operation is a polygon operation: brush add and erase, lasso, union, subtract and split, ripple and outline offsets, and Clip. The mature Rust engine for those, i_overlay (releasing since 2023, the backend of geo), is polygon-native. The Bézier boolean options were explicitly early-stage when we decided: linesweeper called itself "early beta" and i_curve was two months old. Béziers would mainly have bought smooth curve handles for a pen tool, which v1 defers.

To keep stored outlines light and editable, brush strokes are simplified on commit (geo RDP, tolerance tied to brush size and zoom). Every stored vertex is an editable node. The jagged look of fantasy coasts comes from **Roughness**: fractal detail that `core` derives deterministically from the stored outline plus amount, scale and seed, and caches. Rendering, Clip, picking and export all use that one roughened outline, so what you see is what clips, what you click and what exports.

## Considered options

- **Bézier storage** with linesweeper or i_curve booleans: rejected for v1 because the boolean layer is too young, and kurbo has no direct fitter from brush points to Béziers.
- **Hybrid** (store Béziers, flatten for booleans, refit afterwards): rejected because each edit loses a little accuracy and the losses add up.
- **Roughness computed on the GPU in `render`**: rejected because Clip and picking would need a CPU approximation that could disagree with the screen.

## Consequences

- kurbo stays for curves elsewhere (glyph outlines; later the pen tool and curved text). A future pen tool needs either Bézier rings alongside polygons or flattening on commit.
- Outward shore effects (ripple lines) from all Landmasses in a Layer draw beneath every Landmass fill in that Layer. This is a deliberate, narrow exception to "one ordered tree decides stacking".

## Amendment: the Roughness origin is kept with the outline (format 1.24)

Roughness seeds each edge from its end points relative to an origin, so moving a whole outline keeps its coastline. That origin used to be the outline's first stored vertex. A Land brush stroke, an erase or a node edit that covered or moved that vertex changed the origin and so re-rolled the **whole** coast, up to the full amount on the far side (#736). The live preview couldn't find the stretches that changed either, and fell back to the whole coast.

A Landmass or Lake now keeps an optional `roughness_origin`. Without one, Roughness measures from the first vertex, as before, so existing Maps look the same. A Command that would move the first vertex while there is no kept origin first keeps the old first vertex as the origin, in the same step. From then on, an edit changes only the edges it touches. Translate, Transform, Duplicate and Paste move a kept origin with the outline. Split Apart gives every part the origin of the whole, so each part keeps the coast it had. Undo takes the origin away with the edit that kept it.

- **Considered: always keeping an origin**, set when the Landmass or Lake is created. Rejected because every existing Map would need it written in, and most outlines never need one.
- **Considered: measuring from a fixed point**, such as the Canvas origin. Rejected because moving an outline would then re-roll its coast.
- Rivers have no Roughness and are unchanged.
