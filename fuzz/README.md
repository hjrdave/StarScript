# Fuzz targets

Feed random and mutated input to the code that reads Map files and Asset art, to find panics,
hangs and runaway memory use on crafted files (#637, #809). This crate is not a workspace member,
so normal builds, CI and the workspace's `Cargo.lock` don't see it.

| Target | Input | What it calls |
| --- | --- | --- |
| `open_map` | a whole `.ssmap` file | `read_canvas`, `read_preview`, `MapFile::open` |
| `outline_blob` | a Landmass or Lake outline blob | `file::decode_outline_blob` (core's `fuzzing` feature) |
| `art_bytes` | embedded or pack art, PNG or SVG | `Art::from_bytes`, then `rasterise(256)` |

## Running

Needs a nightly toolchain and `cargo-fuzz`:

```sh
rustup toolchain install nightly --profile minimal
cargo +nightly install cargo-fuzz --locked
```

From this folder, write the seed inputs once, then run a target:

```sh
cargo +nightly run --bin make_seeds
cargo +nightly fuzz run open_map corpus/open_map -- -max_total_time=300 -max_len=65536 -timeout=10
cargo +nightly fuzz run outline_blob corpus/outline_blob -- -max_total_time=300
cargo +nightly fuzz run art_bytes corpus/art_bytes -- -max_total_time=300 -timeout=10
```

`make_seeds` writes a small Map file with one of each common kind of Object, two outline blobs,
and some of the app's own SVG icons and pack PNGs. Random bytes rarely get past SQLite's header
or a PNG signature, so the fuzzer starts from these and mutates them. `open_map` needs
`-max_len` at least as large as the seed files (40 KB).

A crash is saved under `artifacts/<target>/`. Shrink it with `cargo +nightly fuzz tmin <target>
<file>`, then file it as an issue with the input, or fix it with a regression test in the
crate's tests. To keep looking past a known crash, add `-fork=2 -ignore_crashes=1`.
`corpus/`, `artifacts/` and `target/` are git-ignored.

## Found so far

- `png` 0.18.1 panics on a `PLTE` chunk whose length isn't a multiple of 3. `decode_png`
  refuses such a file first (#809).
- `tiny-skia` 0.12.0 panics on SVGs that draw far outside their size (huge coordinates or
  stroke widths). `Art::from_svg` refuses such an SVG (#814).
