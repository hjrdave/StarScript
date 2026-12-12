# Adding a workspace crate

A new crate under `crates/` or `apps/` must appear in every list below. Nothing ties them
together, so check each one off.

- [ ] `Cargo.toml`: add the crate to `[workspace] members`, and to `[workspace.dependencies]` if
      other crates depend on it.
- [ ] `scripts/check-fast.sh`: add its path-to-crate flag, its package name, and its line in the
      dependents rules, so a change to it also tests the crates that depend on it.
- [ ] `scripts/check-core-deps.sh`: add a check if the crate has dependency rules (an ADR that
      forbids egui, wgpu or `render`, say).
- [ ] `AGENTS.md`: a row in "Where a change goes", the crate in the list of crates with their own
      `AGENTS.md`, and its place in "Conventions" (errors, dependency direction).
- [ ] The crate's own `AGENTS.md`, and a `CLAUDE.md` beside it holding only `@AGENTS.md`.
- [ ] `CODING_STANDARDS.md`: a line pointing at the crate's `AGENTS.md`.
- [ ] `README.md`: a row in the layout table.
