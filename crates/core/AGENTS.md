# starscript-core

Rules for `crates/core` only. The root `AGENTS.md` has everything that applies to every crate.

- Every change to `crates/core` comes with tests.
- `Map::apply`, `execute` and `revert` exist only with core's `test-support` feature, which tests
  and benches enable; production code edits through `History`. `scripts/check-command-rule.sh`
  builds without the feature to prove it.
- `crates/core` also warns on `missing_docs`: every public item gets a one-line `///` comment.
- `insta` snapshots are in `crates/core/tests/it/snapshots/`. After an intended change, run `cargo insta review` (needs `cargo-insta`), or run the tests with `INSTA_UPDATE=always` and check the `.snap` diff.
