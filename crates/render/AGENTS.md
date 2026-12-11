# starscript-render

Rules for `crates/render` only. The root `AGENTS.md` has everything that applies to every crate.

## Golden images

- Golden images are `crates/render/tests/golden/*.png`. They are compared only on a software GPU (lavapipe, WARP); with a hardware adapter only, the tests are smoke tests. Rewrite them with `STARSCRIPT_GOLDEN_UPDATE=1 cargo test -p starscript-render --test golden`. Update them only for an intended visual change, and look at the changed PNGs first.
- Golden images depend on the Mesa version (`crates/render/tests/golden/README.md`). On a mismatch, check the version before suspecting the change, and don't rewrite goldens for a different Mesa.

## Without a GPU

On a machine with no GPU and no software Vulkan driver (lavapipe, `mesa-vulkan-drivers`), the
tests in `crates/render` that need an adapter return early and pass without checking anything:
`crates/render/tests/golden.rs` (it prints `skipping render test`), `it/tiled_export.rs`,
`it/membership.rs` and others. To be sure golden images were compared, run
`STARSCRIPT_REQUIRE_SOFTWARE_GPU=1 cargo test -p starscript-render --test golden`, which fails instead of
skipping.

CI's `golden (Linux lavapipe)` job runs that command for any PR that changes `crates/render`,
`crates/core`, `crates/fonts`, `Cargo.lock` or `rust-toolchain.toml`, so a changed pixel fails the
PR. The other GPU tests (`it/tiled_export.rs`, `it/membership.rs` and the rest) still run only as
smoke tests in CI: say which of those a change touches, so they get checked on a machine with a GPU.
