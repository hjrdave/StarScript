//! Where a PNG export writes, from the Map's export settings.

use std::path::{Path, PathBuf};

use starscript_core::ExportSettings;
use starscript_session::export_path;

#[test]
fn re_export_uses_the_stored_file_name_and_folder() {
    let settings = ExportSettings {
        file_name: Some("world.png".into()),
        ..ExportSettings::default()
    };
    assert_eq!(
        export_path(&settings, Path::new("/maps")),
        Some(PathBuf::from("/maps/world.png"))
    );
    let bare = ExportSettings {
        file_name: Some("world".into()),
        ..ExportSettings::default()
    };
    assert_eq!(
        export_path(&bare, Path::new("/maps")),
        Some(PathBuf::from("/maps/world.png"))
    );
    assert_eq!(
        export_path(&ExportSettings::default(), Path::new("/maps")),
        None
    );
}

#[test]
fn a_name_with_a_directory_is_not_joined_to_the_folder() {
    for name in ["../victim.png", "/tmp/victim.png", "sub/victim", "..", ""] {
        let settings = ExportSettings {
            file_name: Some(name.into()),
            ..ExportSettings::default()
        };
        assert_eq!(export_path(&settings, Path::new("/maps")), None, "{name}");
    }
}
