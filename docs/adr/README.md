# Architecture decision records

One line per ADR, so you can find the ones that touch your change without opening them all. Open the
ADR itself before you change what it decides. A new ADR adds its row here in the same PR, and a PR that
amends or supersedes an ADR updates that ADR's row too.

**Status** is as the ADR states it. *Superseded* records describe code that is gone or was never merged:
read the one that replaces them instead. **Covers** names the crates (`core`, `render`, `desktop`,
`fonts`) and features the decision shapes.

| ADR | Status | Decision | Covers |
| --- | --- | --- | --- |
| [0001](0001-rust-stack-and-monorepo-layout.md) Rust stack and monorepo layout | accepted; renderer-swap part superseded by 0009; rows amended by 0002, 0003, 0005; layout amended by 0029 | Rust with egui/eframe and wgpu; `core` never depends on egui or wgpu; the crate layout | all crates, dependencies |
| [0002](0002-coastlines-are-polygons.md) Coastlines are polygons | accepted (amends 0001) | Landmass and Lake outlines are `f64` polygon rings with generated Roughness, not Bézier paths; i_overlay for booleans | core: geometry, land tools; render: outlines |
| [0003](0003-stamps-silhouettes-and-depth-sort.md) Stamps, Silhouettes and Depth sort | accepted (amends 0001) | Asset art is SVG or PNG; each Asset has a Silhouette so overlapping Stamps hide each other; Depth sort | core: Assets; render: atlas, Stamps |
| [0004](0004-commands-compile-to-ops.md) Commands compile to Ops | accepted | Every Map edit is a Command compiled to a few primitive Ops with inverses; Undo, journal and change notification use Ops | core: commands, history; every crate that edits a Map |
| [0005](0005-sqlite-map-file-and-recovery-journal.md) SQLite Map file and recovery journal | accepted (amends 0001) | A Map is one `.ssmap` SQLite file with incremental saves and a recovery journal keyed by save generation | core: file format, recovery |
| [0006](0006-labels-use-named-styles-and-bundled-fonts.md) Named Label styles and bundled fonts | accepted | A Label refers to a named Label style; only bundled OFL fonts are used | core: Labels; fonts; render: text; desktop: Label panel |
| [0007](0007-tiled-streaming-png-export.md) Tiled, streaming PNG export | accepted | Exports render in tiles sized from the GPU limit, with overlap, streamed row by row into the PNG encoder | render: export; desktop: export |
| [0008](0008-ci-testing-and-distribution.md) CI, testing and distribution | accepted | GitHub Actions with software-GPU golden tests; cargo-packager releases for Linux x86_64, Windows x86_64, macOS arm64 | CI, render: golden tests, packaging |
| [0009](0009-lyon-is-the-only-vector-renderer.md) Lyon is the only vector renderer | accepted; supersedes part of 0001 | No `VectorRenderer` trait: `CanvasRenderer` uses `LyonRenderer` directly | render |
| [0010](0010-typed-gesture-tokens.md) Typed gesture tokens | accepted | A gesture (a run of Commands that makes one Undo step) is opened with a typed token | core: history; desktop: tools |
| [0011](0011-export-settings-are-outside-commands.md) Export settings outside Commands | accepted; amended by 0020 | `Map.export_settings` is the one value written outside Commands: a preference, not Map content | core: Map, file; desktop: export dialog |
| [0012](0012-rivers-are-paths-with-generated-outlines.md) Rivers are paths with generated outlines | accepted (amends 0002) | A River stores a path of points with widths, meander and seed; its outline is generated | core: Rivers; render: water |
| [0013](0013-layers-belong-to-one-of-four-categories.md) Layers belong to four categories | **superseded by 0014**; never merged | Fixed Layer categories. Do not follow | — |
| [0014](0014-layers-are-flat-and-a-group-is-a-folder.md) Layers are flat; a Group is a folder | proposed (supersedes 0013); amended by 0018 | The Layers panel is one flat list, and a Group is a folder | core: tree; desktop: Layers panel |
| [0015](0015-landmass-fill-style-grain-and-mottle.md) Landmass Fill style: grain and mottle | accepted; amended for texture images; addendum: Aged finish replaces Mottled | A Landmass has a Fill style (grain, mottle, texture); the GPU draws them in `fill.wgsl` | core: Landmass; render: fill shader; desktop: Map/land panels |
| [0016](0016-shore-glow-and-water-lines.md) Shore glow and water lines | accepted; superseded in part by 0025; drawing amended by 0023 | A Shore style adds an outer glow and short water lines | core: Shore style; render: Shore |
| [0017](0017-color-painting-uses-map-level-vector-strokes.md) Color painting with vector strokes | **superseded by 0026** (paint removed) | Paint as Map-level vector strokes. Do not follow | — |
| [0018](0018-objects-are-layers-and-containers-are-groups.md) Every Object is a Layer; containers are Groups | accepted (amends 0014); amended by 0022 | Objects sit at the top level beside Groups in one Stacking order; tools never create a Group | core: tree; desktop: Layers panel, tools |
| [0019](0019-edits-upload-only-the-changed-objects-geometry.md) Edits upload only changed geometry | accepted | An edit re-tessellates and uploads only the changed Objects' geometry, to meet the 16.6 ms frame budget | render: scene, upload; performance |
| [0020](0020-brush-settings-are-saved-outside-commands.md) Brush settings outside Commands | accepted (amends 0011); amended by 0026 | Each brush mode's settings are saved with the Map, outside Commands | core: Map, file; desktop: brush tools |
| [0021](0021-stroke-width-is-applied-in-the-vertex-shader.md) Stroke width in the vertex shader | accepted | Outline width is applied in the vertex shader, so a width change doesn't re-tessellate | render: strokes, shaders; performance |
| [0022](0022-each-scatter-stroke-makes-a-group.md) Each scatter stroke makes a Group | accepted (amends 0018) | A Stamp tool scatter stroke puts its Stamps in a new Group: the one exception to 0018 | core: commands; desktop: Stamp tool |
| [0023](0023-shore-gradients-are-shaded-fills-between-rings.md) Shore gradients are shaded fills | proposed (amends 0002, 0016) | Inner shade and Outer glow are shaded fills between rings, not stepped bands, with a Falloff | render: Shore; core: Shore style |
| [0024](0024-raise-and-lower-sculpt-a-temporary-distance-field.md) Raise and Lower sculpt a distance field | accepted; amended by #937, #975 (read the amendments) | Raise/Lower sculpt a temporary signed-distance field around the stroke and store the result as polygons | core: land sculpt; desktop: Land Brush |
| [0025](0025-lakes-are-noise-fields-cut-into-stored-outlines.md) Lakes are noise fields | accepted; supersedes part of 0016 | The Lake Brush cuts lobed noise-field shapes into stored outlines; Lakes draw flat with a glow | core: Lakes; render: water |
| [0026](0026-paint-is-removed.md) Paint is removed | accepted (supersedes 0017; amends 0020) | The Paint tool, paint strokes and their Commands, file key and drawing pass are removed | core, render, desktop |
| [0027](0027-lakes-are-clipped-to-land-when-drawn.md) Lakes are clipped to land when drawn | accepted | A Lake is clipped to land when drawn; its stored outline is left as painted | render: water; core: Lakes |
| [0028](0028-a-dragged-object-draws-its-last-meshes-moved.md) A dragged Object reuses its meshes | proposed | A dragged Object draws its last meshes with an offset instead of rebuilding them each frame | render: scene; desktop: Select tool |
| [0029](0029-headless-editing-lives-in-starscript-session.md) Headless editing lives in starscript-session | accepted (amends 0001) | A new crate `session` holds the Session (Map, History, Selection, Map file) and the editing operations the desktop app, CLI and MCP server share; it never depends on egui, wgpu or `render` | session; desktop: Editor; future CLI and MCP server |
| [0030](0030-the-reference-image-is-map-level-state.md) The reference image is Map-level state | proposed | The picture traced over is one optional `ReferenceImage` on the Map, not an Object; core reads only its header, stores it in two meta keys and never exports it | core: Map, Commands, file, export |
| [0031](0031-labels-follow-a-baseline.md) Labels follow a Baseline | accepted | A Label's text follows a straight line, its arch or a stored curve of points; core places glyphs from given advances, and text longer than the curve runs on past its ends | core: Label, Commands, file |
| [0032](0032-grids-are-objects-with-generated-lines.md) Grids are Objects with generated lines | accepted | A Grid Object stores square or hex settings; core generates its lines for an area and the cell lookups snapping needs | core: Grid, Commands, file |
| [0033](0033-paths-are-smoothed-lines-with-a-stored-style.md) Paths are smoothed lines with a stored style | accepted | A Path stores its points and Path style; its line is smoothed with the River's curve, and core gives the dash and dot spans | core: Path, Commands, file |
