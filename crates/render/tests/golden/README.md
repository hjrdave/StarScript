# Golden images

Compared by the tests in `crates/render/tests/golden/*.rs`, only on a software adapter (lavapipe, WARP).

Last rewritten with Mesa 25.2.8 lavapipe (Vulkan, LLVM 20.1.2), the newest Mesa in Ubuntu 24.04's
archive. Other Mesa versions differ in the antialiasing of edges and text, and some fail the
tolerance. To rewrite them after an intended visual change, or to move to a newer Mesa:

```sh
STARSCRIPT_GOLDEN_UPDATE=1 cargo test -p starscript-render --test golden
```

It rewrites only the images that are missing or no longer match within the tolerance, and prints
`rewrote golden image <name>` for each (run with `-- --nocapture` to see them). An image that still
matches is left as it is, so the run's noise doesn't show up as a change. Look at the changed PNGs
before committing them. Say the Mesa version in the commit message.
