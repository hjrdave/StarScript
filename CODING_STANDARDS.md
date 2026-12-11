# Coding standards

An index for review tools: the rules live in the files below, and this page only says which ones
apply to a change.

## Every change

- [`AGENTS.md`](AGENTS.md): "Rules", "Lint policy", "Conventions" and "Language and design".
  The checks in its "Before you call work done" enforce part of it; the rest is for the reviewer.
- [`CONTEXT.md`](CONTEXT.md): the domain terms.
- [`docs/adr/README.md`](docs/adr/README.md): the architectural decisions, by crate and feature.

## By crate

- `crates/core`: [`crates/core/AGENTS.md`](crates/core/AGENTS.md)
- `crates/session`: [`crates/session/AGENTS.md`](crates/session/AGENTS.md)
- `crates/render`: [`crates/render/AGENTS.md`](crates/render/AGENTS.md)
- `apps/desktop`: [`apps/desktop/AGENTS.md`](apps/desktop/AGENTS.md)
- `crates/fonts`: the root rules only

## UI changes in `apps/desktop`

- [`docs/design/design-system.md`](docs/design/design-system.md): the design standard's index.
  Check the diff against the topic files in [`docs/design/system/`](docs/design/system/) that it
  touches.
- [`docs/design/presets.md`](docs/design/presets.md): preset rows.

## Changes on the editing or drawing path

- [`docs/design/performance.md`](docs/design/performance.md): the frame-time budget.
