# The reference image is Map-level state, not an Object

Status: proposed (builds on ADR 0004 and ADR 0005). Issue #1141.

## Context

Tracing an existing map, as with Wonderdraft's Trace tool, needs a picture under the Map: the
user loads a PNG or JPEG, places, scales and fades it, draws over it, and exports a Map that
does not include it. Core needs a model for it, Commands to edit it, and a place in the Map
file. Desktop UI and drawing come later, in their own issues.

The picture could be a new Object kind (an Image) or Map-level state beside the background.

## Decision

- **Map-level state.** A Map has at most one reference image, `Map::reference_image()`, an
  `Option<ReferenceImage>`: the encoded bytes (a `Blob`) and a `ReferencePlacement` (the
  workspace position of its top-left corner, its scale in Canvas units per image pixel, and
  its opacity from 0 to 1). It is not in the Layer tree.
- **Commands and Ops.** `SetReferenceImage` (bytes and placement, replacing any other),
  `MoveReferenceImage`, `ScaleReferenceImage`, `SetReferenceImageOpacity` and
  `RemoveReferenceImage`, each one undoable step through `History` (ADR 0004). They compile to
  two Ops: `SetReferenceImage` swaps the whole image (or none), and `SetReferencePlacement`
  swaps only its placement, so moving or fading a large picture costs its Undo history no
  copy of the bytes.
- **No decoding.** Core reads only the image's header, without a new dependency: the PNG IHDR
  chunk or the JPEG start-of-frame segment gives the format and pixel size, so
  `ReferenceImage::rect` can say what area it covers. A Command refuses bytes whose header
  can't be read. Decoding the pixels is left to render.
- **File.** From format 1.35 the placement is JSON under the `reference_image` meta key and
  the bytes are stored as they are under `reference_image_data` (ADR 0005). A Map without one
  has neither key. A file with only one of them, out-of-range settings or bytes that are not a
  PNG or JPEG is damaged. The bytes are not in the `blobs` table: that holds the files of
  embedded Assets and fonts, which are keyed and kept by their records.
- **Never exported.** `export_view` is what an export draws: the Map's view without the
  reference image. A template made from a Map leaves it out too.
- **Drawn under the Layers.** Render will draw it over the background and under every
  Layer, at its opacity. It is never picked, selected, locked, grouped or clipped.

## Considered options

- **An Image Object kind.** It would get Stacking order, Lock, Groups, Links, Clip and
  selection for free, but a reference image wants none of them: it is always under the Map,
  never exported, and at most one. Every place that walks Objects (render, export, credits,
  pick, paste) would have to skip it, and a forgotten skip would export it. It would also add
  to the Object kind that several other features are extending at once.
- **Decoding in core** with the `image` crate, to know the pixel size. Reading the header is
  a few lines and needs no dependency.
- **The bytes in the `blobs` table.** It would share the content-hash store, but that table is
  managed with the embedded Asset and font records; a second owner would complicate keeping
  and removing its rows.

## Consequences

- The desktop app will need a way to load, place and remove the reference image, and render a
  pass that draws it in the editor only. Neither exists yet.
- Today exports leave it out only because render does not draw it. The issue that makes render
  draw it must route PNG export through `export_view` (or skip the pass when exporting) and test
  that an export is unchanged by a reference image.
- A Map can hold only one reference image. More would need a list, a new minor format and an
  amendment to this ADR.
