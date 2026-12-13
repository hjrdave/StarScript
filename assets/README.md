Default Asset packs and bundled fonts, shared by the app and the website.

- `packs/<pack>/`: one folder per built-in Asset pack, each with a `pack.toml` manifest. The
  format is documented in `crates/core/src/asset/mod.rs`, and a small example pack lives in
  `crates/core/tests/it/packs/test-pack/`.
- `templates/`: the templates new Maps start from (`crates/core/src/template.rs`).
- `themes/`: the built-in Map themes, one TOML theme file each (`crates/core/src/theme/`, ADR 0039).

Installed builds ship this folder read-only beside the app. `starscript_core::asset::assets_dir`
is the one place that resolves it; set `STARSCRIPT_ASSETS_DIR` to point the app elsewhere.

`packs/textures/` holds seamless textures for Fill styles. Its PNGs are generated from noise, not
drawn or downloaded. Regenerate them from the repository root with:

```
cargo run -p starscript-render --bin textures
```

(edit `crates/render/src/bin/textures.rs` to change one, and `packs/textures/pack.toml` to add one).

Generate Silhouettes for a pack's outline art with:

```
cargo run -p starscript-render --bin silhouettes -- assets/packs/<pack>
```

Import a Wonderdraft asset pack as an Asset pack, with its Silhouettes, with:

```
cargo run -p starscript-render --bin import-wonderdraft -- <wonderdraft-pack> <new-pack-folder>
```

Wonderdraft packs carry no license, so the new `pack.toml` says `TODO` for its license and
author. Check the pack's license before using or sharing it, and never add a converted pack to
this folder unless its license allows that.
