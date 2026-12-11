//! Exporting a Map without a window: where a PNG export writes, and the Export Region maths.
//! Drawing the PNG needs wgpu, so the export itself lives in `starscript-render` (ADR 0029).

pub mod region;

use std::path::{Path, PathBuf};

use starscript_core::{ExportSettings, is_plain_file_name};

/// The PNG to write for `settings` in `directory`. `None` before the settings have a file
/// name, when there is nothing to re-export to, and when the name is not a bare file name,
/// which would write outside `directory`.
pub fn export_path(settings: &ExportSettings, directory: &Path) -> Option<PathBuf> {
    let name = settings
        .file_name
        .as_deref()
        .filter(|name| is_plain_file_name(name))?;
    let mut name = name.to_owned();
    if !name.to_ascii_lowercase().ends_with(".png") {
        name.push_str(".png");
    }
    Some(directory.join(name))
}
