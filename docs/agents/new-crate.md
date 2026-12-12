# Adding a workspace crate

A new crate under `crates/` or `apps/` is named in several lists that nothing ties together.
Go through each one.

- [ ] An ADR for the new crate and its dependency rules (`AGENTS.md`, "Language and design"),
      with a row in `docs/adr/README.md`; name the crate in the **Covers** column of the ADRs
      that apply to it.
- [ ] `Cargo.toml`: add the crate to `[workspace] members`, and to `[workspace.dependencies]` if
      other crates depend on it.
- [ ] `scripts/check-fast.sh`: add the crate to every list: the flag initialiser, the `--all`
      line, the path `case`, the workspace-wide inputs line, the dependents rules and the
      `crates=` package names. A list it misses silently skips the crate.
- [ ] `scripts/check-core-deps.sh`: add a check if the crate has dependency rules (an ADR that
      forbids egui, wgpu or `render`, say).
- [ ] `AGENTS.md`: a row in "Where a change goes", and its place in "Conventions" (errors,
      dependency direction).
- [ ] If the crate has rules of its own: its own `AGENTS.md`, a `CLAUDE.md` beside it holding
      only `@AGENTS.md`, the crate in root `AGENTS.md`'s list of crates with an `AGENTS.md`, and
      a line in `CODING_STANDARDS.md` pointing at it. Otherwise `CODING_STANDARDS.md` lists it
      under "the root rules only".
- [ ] `README.md`: a row in the layout table.
- [ ] `CONTEXT.md`: if the crate introduces a domain term, its glossary entry.
- [ ] Integration tests go in one `tests/it/` binary (`tests/it/main.rs` declaring each file as
      a module, shared helpers in one module of it), so they compile and link once. Add a
      separate binary only for a test with its own harness, like `golden` or `frame_time`.

## Adding a dependency

After adding a dependency, every `--locked` command fails until `Cargo.lock` catches up: run one
cargo command with `--offline` instead (or with neither flag, if the crate was never fetched on
this machine), then go back to `--locked`.
