# Coding standards

An index for review tools: the rules live in the files below, and this page only says which ones
apply to a change.

## Every change

- [`AGENTS.md`](AGENTS.md): "Rules", "Lint policy", "Conventions" and "Language and design".
  Tooling enforces part of it (`clippy.toml`, `deny.toml`, the `scripts/check-*.sh` checks); the
  rest is for the reviewer.
- [`CONTEXT.md`](CONTEXT.md): the domain terms (Map, Object, Layer, Landmass, Stamp...) for code,
  docs, UI text and commit messages.
- [`docs/adr/README.md`](docs/adr/README.md): the architectural decisions, with the crates and
  features each covers. A change that departs from one needs a new ADR.

## By crate

- `crates/core`: [`crates/core/AGENTS.md`](crates/core/AGENTS.md)
- `crates/render`: [`crates/render/AGENTS.md`](crates/render/AGENTS.md)
- `apps/desktop`: [`apps/desktop/AGENTS.md`](apps/desktop/AGENTS.md)

## UI changes in `apps/desktop`

- [`docs/design/design-system.md`](docs/design/design-system.md): the design standard's index.
  Check the diff against the topic files in [`docs/design/system/`](docs/design/system/) that it
  touches.
- [`docs/design/presets.md`](docs/design/presets.md): preset rows.

## Changes on the editing or drawing path

- [`docs/design/performance.md`](docs/design/performance.md): the frame-time budget.
