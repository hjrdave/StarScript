# Wonderdraft features StarScript is missing

A list of features Wonderdraft has that StarScript Desktop does not, as of `master` on
2026-12-09 (after #969). It is a planning aid for filing issues. It is not a spec, and each gap
still needs its own issue and, where the behavior isn't obvious, a Discovery in Wonderdraft
(see `discovery/`).

## How this was made

- **StarScript** was checked against the source, not the spec: the tools in
  `apps/desktop/src/workspace/tools/mod.rs`, the Object kinds in `crates/core/src/node.rs`
  (Landmass, Lake, River, Stamp, Label), the menu Commands in `apps/desktop/src/app/menus.rs`,
  the background model, the export code and the ADRs.
- **Wonderdraft** was taken from its manual (its contents list the Landmass Wizard, Heightmap
  Importer, Trace, Grid, Frame, Scale Creator and Windrose tools), the developer's feature FAQ,
  the 1.1 changelog and the earlier Discovery reports. Wonderdraft was not opened for this
  report. Rows marked **(unconfirmed)** come from memory of the app and should be checked in
  Wonderdraft before an issue is filed.

## What StarScript already covers

So the gaps below are read in context, these Wonderdraft-equivalent features exist and are not
listed again: Land Brush (Paint, Erase, Lasso, Raise, Lower, Irregularity), Roughness, node
editing, Union / Subtract / Split apart, the Lake Brush, Rivers (points with widths, meander,
bend seed), Shore styles (outline, ripples, inner shading, glow, water lines), Landmass Fill
styles (Flat, Aged), the background (water color, Mottled / Aged / Cloudy paper textures,
grain, stains, vignette, wave marks), Stamps and the Scatter brush (density, spacing, size and
rotation jitter, random flip, Variant modes), the Stamp Eraser, placement constraints, Depth
sort, Silhouettes, Labels with Label styles and halo, Wonderdraft sprite pack import, layers
and Groups, Lock, Pin, Links, Clip, Artboards, align and distribute, copy and paste, undo with
a History panel, templates, and tiled PNG export with a custom region and DPI.

StarScript also has things Wonderdraft lacks (non-destructive Objects, per-Object layers,
Links, Artboards, crash recovery, an agent-drivable Command API). Those are outside this
report.

## Gaps

Priority is a suggestion: **High** means mapmakers coming from Wonderdraft would miss it on the
first map; **Medium** soon after; **Low** is niche or polish.

### 1. Map creation

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Landmass Wizard**: generates random continents and islands from settings (amount of land, scale, seed), with a preview to re-roll | None. Every Landmass is drawn by hand | High |
| **Heightmap Importer**: turns a grayscale or black-and-white image into land, with a sea-level threshold | None. No image can become a Landmass | Medium |
| Map size presets for common print and screen sizes **(unconfirmed)** | New Map takes a width, height and scale; no presets (out of scope in Phase 2) | Low |

### 2. Terrain and ground

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Ground painting**: paint colors and ground textures (grass, sand, snow...) onto the land with soft brushes, with 3 brush patterns, keeping the canvas texture's detail | None. Color painting was removed (ADR 0026); land has one Fill style per Landmass | High (the owner's decision in ADR 0026 should be revisited first) |
| **Biome / texture regions**: different land textures in different areas **(unconfirmed)** | One Fill style per Landmass; no area-based textures | Medium |
| Regenerate or re-detail a coastline from its theme **(unconfirmed)** | Roughness gives detail; no one-step regenerate | Low |

### 3. Paths and borders

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Path tool**: roads, trails, sea routes and borders, with automatic natural bending and smoothing, Shift for straight segments, Alt to snap their angles, box select of paths | None. The River is the only path-like Object | High |
| **Path styles**: solid, dashed, dotted, textured and double-line strokes, with width and color, saved as presets | None | High (comes with the Path tool) |
| Political borders and regions: a filled or outlined area with a colored edge **(unconfirmed)** | None. A Landmass can't be used as a tinted overlay region | Medium |

### 4. Assets and Stamps

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Drop-in custom assets**: put PNGs in the user asset folder (sprites, textures, paths, brushes, themes, fonts) and they show up | Asset packs need a `pack.toml`; Wonderdraft sprite packs can be imported (#602). Wonderdraft textures, path styles, brushes, themes and fonts in a pack are not imported | Medium |
| Recoloring sprites with custom colors at placement, including multi-color sprites **(unconfirmed for multi-color)** | Tint and fill color per Stamp; no per-region recolor of multi-color art | Low |
| Stamp vertical flip **(unconfirmed)** | Horizontal flip only | Low |

### 5. Labels and text

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Curved labels**: text that follows an arc or a drawn curve | None. Labels are straight, rotated text (curved text is post-v1 in the v1 spec) | High |
| **Label boxes**: a frame or banner drawn behind a Label, with its own style | None. Labels have only a halo | Medium |
| **System and custom fonts**: any installed font, plus fonts from asset folders | Bundled OFL fonts only (ADR 0006) | Medium |
| Label drop shadow **(unconfirmed)** | Halo only | Low |

### 6. Map furniture

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Grid tool**: square and hex grid overlay with position, rotation, cell size, color, line thickness and opacity, drawn on export | None | High (battle maps, hex crawls) |
| **Frame tool**: a decorative border around the map, from styles | None. A frame can only be built from Stamps by hand | Medium |
| **Scale Creator**: a scale bar from the Map's scale, with units and divisions | None, although every Map already stores a real-world scale | Medium |
| **Windrose tool**: compass roses with radiating rhumb lines across the map | None. A compass rose can only be a Stamp, with no rhumb lines | Medium |
| **Measuring tool**: measure a distance on the map in its real-world units | None | Low |

### 7. Reference and tracing

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Trace tool**: load a reference image under the map, set its opacity, position and scale, and draw over it; it is not exported | None. No image can be put on the Canvas at all | High |

### 8. Themes and look

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| **Map themes**: one choice sets land texture, ocean texture, coastline style and colors at once; users can make and share their own | Templates set these for a new Map; Shore and Fill presets exist per Object. No theme can be applied to an existing Map, and no theme files are shared | Medium |
| Image textures for land and ocean (bitmap textures from assets) | Procedural Fill styles and background textures only | Low |

### 9. Export

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| JPEG export, for smaller files **(unconfirmed)** | PNG only (formats beyond PNG are post-v1) | Low |
| Export at map resolution with the grid, frame and scale bar baked in | Nothing to bake in yet (see section 6) | Comes with section 6 |

### 10. Editing conveniences

| Wonderdraft feature | StarScript today | Priority |
| --- | --- | --- |
| Snapping (paths to angles, Objects to the grid) | Shift snaps rotation to 15° and constrains drags; no snapping to a grid or to other Objects | Low |
| Symmetry or mirror drawing **(unconfirmed)** | None | Low |

## Suggested order

1. **Trace tool** (reference image): small, and it unblocks people redrawing existing maps.
2. **Path tool with path styles**: roads and borders are on most fantasy maps; it can reuse the
   River's path model (ADR 0012).
3. **Curved labels**: the most visible typographic gap.
4. **Grid tool**: square and hex, for tabletop users.
5. **Landmass Wizard**: the fastest way to a first map.
6. **Scale bar and windrose**, then **frames**.
7. **Ground painting**: decide first whether ADR 0026's reasons still hold.
8. Heightmap import, system fonts, themes, fuller Wonderdraft pack import, JPEG.

Several of these need a new Object kind (Path, Grid, Image), which needs a Command, file format
and render work across all three crates and probably an ADR each.

## Sources

- Wonderdraft manual, contents and getting-started chapter (copy on Scribd):
  <https://www.scribd.com/document/827630328/Manual>
- Wonderdraft features FAQ by the developer (r/wonderdraft, 2018):
  <https://www.reddit.com/r/wonderdraft/comments/9f3vte/faq_features_list_roadmap/>
- Wonderdraft changelog (r/wonderdraft wiki): <https://www.reddit.com/r/wonderdraft/wiki/changelog>
- PC Gamer overview: <https://www.pcgamer.com/create-the-fantasy-map-of-your-dreams-with-wonderdraft/>
- Earlier Discovery: [`discovery/wonderdraft-raise-lower.md`](discovery/wonderdraft-raise-lower.md)
