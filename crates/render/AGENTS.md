# starscript-render

Rules for `crates/render` only. The root `AGENTS.md` has everything that applies to every crate.

## Golden images

- Golden images are `crates/render/tests/golden/*.png`. They are compared only on a software GPU (lavapipe, WARP); with a hardware adapter only, the tests are smoke tests. Rewrite them with `STARSCRIPT_GOLDEN_UPDATE=1 cargo test -p starscript-render --test golden`. Update them only for an intended visual change, and look at the changed PNGs first.
- Golden images depend on the Mesa version (`crates/render/tests/golden/README.md`). On a mismatch, check the version before suspecting the change, and don't rewrite goldens for a different Mesa.

## Without a GPU

On a machine with no GPU and no software Vulkan driver (lavapipe, `mesa-vulkan-drivers`), the
tests in `crates/render` that need an adapter return early and pass without checking anything:
`crates/render/tests/golden/` (it prints `skipping render test`), `it/tiled_export.rs`,
`it/membership.rs` and others. To be sure golden images were compared, run
`STARSCRIPT_REQUIRE_SOFTWARE_GPU=1 cargo test -p starscript-render --test golden`, which fails instead of
skipping.

CI's `golden (Linux lavapipe)` job (ADR 0008, "Gates") runs that command for every PR that
touches `crates/render`, `crates/core` or `crates/fonts`, so the golden images are compared there.
It runs only the `golden` target: say which of the other adapter tests (`it/tiled_export.rs`,
`it/membership.rs`...) a change touches, so they get checked on a machine with a GPU.

In a Claude Code cloud session, `.claude/hooks/session-start.sh` installs the pinned toolchain
and fetches crates. All six commands in root `AGENTS.md`, "Before you call work done", run there.
The container has no GPU. The hook also tries to install lavapipe (`mesa-vulkan-drivers`) and
prints `lavapipe not installed (...)` if it can't. Check with `dpkg -s mesa-vulkan-drivers`. If
lavapipe is installed, the render tests run on it and the `golden` test binary compares golden
images; if it is not, the tests skip as described above.
