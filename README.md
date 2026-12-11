<p align="center">
  <img src="apps/desktop/packaging/StarScript_Logo.svg" alt="StarScript logo" width="160">
</p>

<h1 align="center">StarScript</h1>

<p align="center">
  <strong>A native app for drawing fantasy maps, where nothing is ever baked into pixels.</strong>
</p>

<p align="center">
  <a href="https://github.com/hjrdave/StarScript/actions/workflows/ci.yml"><img src="https://github.com/hjrdave/StarScript/actions/workflows/ci.yml/badge.svg?branch=master" alt="CI"></a>
  <a href="https://github.com/hjrdave/StarScript/actions/workflows/nightly.yml"><img src="https://github.com/hjrdave/StarScript/actions/workflows/nightly.yml/badge.svg?branch=master" alt="Nightly"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/hjrdave/StarScript" alt="License: MIT"></a>
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/rust-1.97-orange?logo=rust" alt="Rust 1.97"></a>
  <img src="https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-6d57a5" alt="Platforms: macOS, Windows, Linux">
  <a href="https://github.com/hjrdave/StarScript/issues"><img src="https://img.shields.io/github/issues/hjrdave/StarScript" alt="Open issues"></a>
</p>

---

## What it is

StarScript is a desktop app for drawing fantasy maps: continents and islands, lakes and rivers,
mountains, forests and towns, labels and a finished PNG to share. It runs natively on macOS,
Windows and Linux and draws everything on the GPU, so large maps stay fast.

Its defining idea is **Figma-style layers**. Every Landmass, Lake, River, Stamp and Label is an
Object of its own, a row in the Layers panel that you can select, move, restyle, hide, lock or
delete at any time. Coastlines stay editable shapes, placed Assets stay placed Objects, and no
edit is flattened into the image.

## Why it was made

Most fantasy map makers, Wonderdraft among them, paint straight onto a raster. That is quick to
start with, but once land is painted it is pixels: reshaping a coastline, moving a mountain range
or restyling a shore means painting over your own work. StarScript keeps the same friendly,
brush-first way of drawing and stores the result as vectors and Objects instead, so a Map stays
editable from the first stroke to the final export.

It is also built to last and to be driven by more than a mouse:

- **Safe.** A Map is a single SQLite file with a recovery journal, so a crash doesn't cost you
  your work ([ADR 0005](docs/adr/0005-sqlite-map-file-and-recovery-journal.md)).
- **Scriptable.** Every edit goes through a Command API that is independent of the UI
  ([ADR 0004](docs/adr/0004-commands-compile-to-ops.md)), so a planned CLI and MCP server can let
  scripts and AI agents build and edit Maps too.
- **Fast.** Rust, wgpu and lyon draw the Canvas and the export with the same renderer, so what
  you see is what you export.

## Features

- **Land:** paint Landmasses with a brush or lasso, raise and lower them, and merge, subtract or
  split them. Coastlines get deterministic fractal roughness and shore styling.
- **Water:** Lakes and Rivers as editable shapes, with ripple lines, shore glow and gradients.
- **Assets:** place and scatter Stamps from built-in packs, with depth sort and clip-to-land.
- **Labels:** text in named styles with bundled fonts.
- **Layers and Groups:** a layer tree with visibility, lock, opacity and pinning.
- **Artboards:** a Canvas plus extra boards for legends, insets and scratch work.
- **Export:** tiled, streaming PNG export of maps of any size.

## Getting started

StarScript is in active development and has no release yet. To build it from source you need
[Rust](https://rustup.rs); `rust-toolchain.toml` installs the pinned toolchain for you.

```sh
git clone https://github.com/hjrdave/StarScript.git
cd StarScript
cargo run --release -p starscript-desktop
```

Packaging for each platform is described in [`docs/packaging.md`](docs/packaging.md).

## Repository layout

| Path | What's there |
| --- | --- |
| [`crates/core`](crates/core) | The Map model, Commands and Ops, geometry and the file format. No UI or GPU code. |
| [`crates/session`](crates/session) | Headless editing: an open Map with its History, Selection and Map file, shared by every app. |
| [`crates/render`](crates/render) | wgpu drawing of the Canvas and PNG export. |
| [`crates/fonts`](crates/fonts) | Bundled fonts for Labels. |
| [`apps/desktop`](apps/desktop) | StarScript Desktop: the egui app, its tools and panels. |
| [`apps/cli`](apps/cli), [`apps/mcp`](apps/mcp), [`apps/docs`](apps/docs) | Reserved for the CLI, MCP server and docs site. |
| [`assets`](assets) | Built-in Asset packs, fonts and templates. |
| [`docs`](docs) | The [v1 spec](docs/spec/v1.md), [ADRs](docs/adr/README.md) and research. |

## Contributing

Start with [`CONTEXT.md`](CONTEXT.md), the glossary of terms used across code, docs and UI, then
[`AGENTS.md`](AGENTS.md) for the workflow, rules and the checks to run before a pull request.
Architectural decisions are recorded in [`docs/adr`](docs/adr/README.md). Report security
issues as [`SECURITY.md`](SECURITY.md) describes.

## License

StarScript is released under the [MIT License](LICENSE). Bundled Asset packs and fonts carry their
own licenses; see [`assets/README.md`](assets/README.md).
