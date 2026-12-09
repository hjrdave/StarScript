# A dragged Object draws its last meshes moved

Status: proposed (builds on ADR 0019, ADR 0021 and ADR 0027). Issue #968.

## Context

Dragging a Landmass with Select issues a `Translate` each frame (through `Editor::gesture_replace`), and the scene draws the moved Landmass as if it were new: it tessellates its fill, shading and Coastline again, and builds its Shore again (ripples, glow, water lines, wave marks). Only the roughened outline (`RoughnessCache`) and the Shore rings (`ShoreRings::follow`) already knew a move from a reshape. On a Map with a Lake (ADR 0027), any edit to land or water built the whole content again, since clip scopes held their own copies of the outlines, and the Clip masks were tessellated and uploaded in full (`set_runs`) on every edit.

Measured with `--frame-time` on an M1 Pro (Metal), release build, full-scale Map, on master (fde2f96): `drag-landmass` runs at p50 48.25 ms, p95 52.10 ms (scene 4.0 ms, render 44.1 ms at p50). The budget is 16.6 ms (#245).

Water lines (Inked hugging lines) and wave marks are seeded from their absolute Canvas position (`land::hugging_lines`), so a Landmass moved by d does not draw the same marks moved by d. Only a real rebuild gives what a fresh build gives.

## Decision

While a gesture is live, a Landmass or Lake that has only moved draws the meshes it last drew, moved. The first frame after the gesture ends draws it anew.

- **Group offset.** `VectorGroup` has an `offset`, zero by default. It is not part of a group's identity for the tessellation cache, so a moved group finds its cached mesh; `resolve` hands out a moved copy (`GroupMesh::translated`), or the cached mesh itself when the offset is zero.
- **Live mode.** `MapScene::set_live`, off by default; `Editor::scene_content` sets it while a gesture is open, and export (`complete_content`) builds with it off even mid-gesture. While live, a Landmass or Lake whose roughened outline is its last one moved by d, and that draws alike otherwise (fill, opacity, fill style, Shore), emits the groups it last drew in each stretch with offset d. It skips its paths, rings, water lines and wave marks. An Object that was reshaped or restyled as well as moved rebuilds its shading, lines and ripples, but while live may still draw its fill and Coastline from its old outline paths, moved; the settle redraws it all. A River's fill and its water-hole masks come from the same outline paths, so while live they too are drawn moved. Labels and Stamps are not affected. An Object whose rings were still being computed when the drag began does not take the fast path for its Shore groups; it only draws slower.
- **Settle.** When the gesture ends, the next `content()` draws every Object that was drawn moved anew, by patching the content. The result is what a scene that was never live gives. The Move Command, History and Undo do not change.
- **Water lines and wave marks slide during a drag** and take their Canvas-seeded look on release. The owner accepted this.
- **Masks share the outline paths.** A clip scope's land fills, a Lake scope's Coastline holes and an attached Group's water holes are drawn from each Object's outline paths, the same `Arc`s its own fill and coast use. They name that Object, so the masks' tessellation cache keeps them per Object, and while live they move with it.
- **Clipped Maps patch in place.** An in-place edit to land or water on a clipped Map patches the content and masks every scope again (scope keys depend only on the tree and draw order), instead of building it all again. A change to anything else still builds it again.
- **Masks on resident pages.** The Canvas updates the masks with `update_runs`, so a moved Landmass writes only its own mask meshes. This finishes ADR 0019's "masks can move later". The masks' cache never builds in the background, so no mask is ever left out (which would show clipped content unclipped).

## Considered options

- **An offset in the shader, per draw.** Rejected for now. A per-draw offset splits the merged draws ADR 0019 keeps (as ADR 0021 found for a per-draw width), and a fill vertex has no spare bytes to carry a per-vertex offset slot (ADR 0021 used the bytes strokes leave free). The CPU copy needs neither.
- **Seeding water lines and wave marks from the Landmass, not the Canvas,** so they move exactly. Not done: it would change how every existing Map looks.

## Measured

`--frame-time`, M1 Pro, Metal, release, full scale:

| script | p50 | p95 | notes | settle |
| --- | --- | --- | --- | --- |
| `drag-landmass`, before | 48.25 ms | 52.10 ms | scene 4.0, render 44.1 | – |
| `drag-landmass`, after | 10.52 ms | 10.76 ms | scene 0.19, render 10.26 | 45 ms |
| `drag-landmass-lake`, after | 15.26 ms | 16.94 ms | upload ~5.2, draw ~8.4 (with profiling) | ~61 ms |

`drag-landmass-lake` is new with this change, so it has no "before".

## Consequences

- A drag on a Map without Lakes runs well inside the budget.
- The Lake case sits at the 16.6 ms budget, because the moved Object's meshes and mask meshes are copied and uploaded every frame. A GPU-side offset is the follow-up, as a new ADR.
- Releasing a drag costs one frame of about 45–65 ms, which draws the moved Objects anew.
- The scene keeps, per Landmass and Lake, the groups it last drew in each stretch. A new input to how a Landmass or Lake draws has to join their look key, or a live drag shows stale styling until release.
- Golden images, tiled export and the other render tests need a software GPU to compare (see `AGENTS.md`); none of them is ever live.
