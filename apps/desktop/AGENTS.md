# starscript-desktop

Rules for `apps/desktop` only. The root `AGENTS.md` has everything that applies to every crate.

## Inside `apps/desktop/src`

Modules are grouped by feature. `lib.rs` declares the groups and re-exports each module at the
crate root (`pub use chrome::theme;`), so `crate::theme` and `starscript_desktop::theme` stay the same
wherever the file lives. A new module goes in its group's `mod.rs` and gets a re-export in `lib.rs`.

- `app/`: `DesktopApp`, the eframe app that ties the groups together
- `workspace/`: Map documents and app state: `document`, `editor`, `shell`, `home`, `tools`,
  `clipboard`, `credits`, `recent`, `folders`, `file_actions`, `update`
- `canvas/`: the Map view: `canvas_view`, `canvas_controls`, `canvas_resize`, `overlay`, `handles`,
  `zoom`, `tessellation`, `frame_time`
- `panels/`: side panels: `layer_tree`, `properties`, `prop_widgets`, `asset_browser`, `label_styles`
- `chrome/`: window chrome: `menu`, `native_menu`, `tab`, `tab_strip`, `tool_dock`,
  `tool_section`, `toast`, `theme`, `icons`
- `dialogs/`: `dialog`, `native_dialog`, `paste_dialog`, `new_map`, `recovery`
- `export/`: `export_dialog`, `export_run` (the progress dialog; the export run itself is in `starscript-render`, the Export Region maths in `starscript-session`)
- `packs/`: `pack_install`, `pack_page`

## UI design

- A new preset row follows `docs/design/presets.md` and uses its shared widgets in `prop_widgets` (`preset_pencil`, `customize_row`, `section_heading`).
- UI work follows the design standard, `docs/design/design-system.md`: an index of topic files in `docs/design/system/`. Read the index, then the topic files your change touches, and build with the tokens and shared widgets they name. When an issue settles a new UI rule, add it, with the issue number, to the topic file that covers it (a color or spacing token in `foundations.md`, the Panel spec in `layout.md`, a widget in `components.md`, UI text in `copy.md`...).

## Lints

`apps/desktop` has its own lint table (it needs `unsafe_code = "deny"`), so keep it in step with
the workspace one in the root `Cargo.toml`.

## Without a GPU

`apps/desktop/tests/frame_time.rs` prints `skipping:` and passes on a machine with no GPU and no
software Vulkan driver. macOS packaging and anything that opens a window can't be checked there
either. Say which of these a change touches, so they get checked on a machine with a GPU.
