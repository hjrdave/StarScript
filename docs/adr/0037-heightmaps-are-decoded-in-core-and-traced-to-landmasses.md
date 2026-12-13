# Heightmaps are decoded in core and traced to Landmasses

Status: accepted (builds on ADR 0002 and ADR 0004). Issue #1159. The reference image (ADR 0030) is still not decoded in core.

## Context

Wonderdraft's Heightmap Importer turns a grayscale or black-and-white image into land. StarScript
needs the same: the user picks a PNG or JPEG, sets a sea level, which shade is land, a smoothing
amount, where on the Canvas it goes and how small a speck may be, watches a preview, and adds the
Landmasses as one Undo step. The tracing belongs in core, with the Landmass Wizard's, so the CLI
and MCP server can import too. Core had no image decoder: ADR 0030 reads only the reference
image's header.

## Decision

- **Decode in core with `png` and `zune-jpeg`.** `Heightmap::decode` takes PNG or JPEG bytes and
  decodes them to one brightness byte per pixel (color weighed as the eye sees it, transparency
  ignored). Both crates were already in `Cargo.lock` (`png` through egui and render, `zune-jpeg`
  through `image`), so core adds no new crates to the tree, and neither pulls in egui or wgpu
  (ADR 0001). An image that would decode to more than 256 MiB is refused before decoding; bytes
  that are not a PNG or JPEG, or that fail to decode, are an error, never a panic.
- **Averaged down to a grid.** The decoded pixels are averaged in blocks to at most `MAX_GRID`
  (512) samples along the longer side, once, at decode. `Heightmap::landmasses(&settings)`
  then traces the grid; it does not touch the Map, so a preview can repeat it as the settings
  change. A 2048 by 2048 PNG decodes in about 30 ms and traces in 5 to 11 ms
  (`benches/heightmap_import.rs`).
- **Traced as the Wizard traces.** The Landmass Wizard's contour tracing, speck dropping,
  simplification and hole handling moved to `land/contour.rs`, and both use it. The image is
  stretched to fill the settings' area. Water enclosed by land is filled in, and land inside it
  dropped, as the Wizard does, so every Landmass is one solid part and Lakes are for the user to
  add: a heightmap's inland basins are more often noise than lakes the user wants.
- **One Command.** `heightmap_command` makes the Wizard's `CreateLandmasses`, so the import is
  one undoable step through `History` (ADR 0004). Nothing new is stored: the outlines are
  ordinary Landmasses (ADR 0002), and the image is not kept, so there is no file format change.

## Considered options

- **`image` with only the `png` and `jpeg` features.** One API for both formats, but it adds a
  layer over the same two decoders, and the workspace's `image` is configured for render's PNG
  needs; core would set its own features on a shared dependency.
- **Decoding in the desktop app and passing core a grid.** Core would stay decoder-free, but the
  CLI and MCP server would each need their own decoding, and the size limit and error handling
  would be repeated.
- **Keeping inland water as Lakes.** Closer to the image, but it would make the importer behave
  differently from the Wizard, and a noisy heightmap would scatter tiny Lakes the user then has
  to remove.
