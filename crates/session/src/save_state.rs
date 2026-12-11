//! The Map file behind a Map, if it has been saved or opened, and whether the Map has changed
//! since.

use std::path::{Path, PathBuf};

use starscript_core::file::{FileError, MapFile};
use starscript_core::{BrushSettings, ExportSettings, Map};
use uuid::Uuid;

/// File extension of Map files.
pub const EXTENSION: &str = "ssmap";

/// The Map file a Map was opened from or last saved to, if any, and what it held then, so
/// whether the Map has unsaved changes can be told. A front end keeps one beside each Session.
#[derive(Debug, Default)]
pub struct SaveState {
    file: Option<MapFile>,
    /// [`Map::revision`] when last saved or opened. A new Map starts unchanged at 0.
    saved_revision: u64,
    /// The export settings when last saved or opened. They are written outside Commands (ADR
    /// 0011) and so leave the revision alone, so they are compared separately.
    saved_export: ExportSettings,
    /// The brush settings when last saved or opened, compared for the same reason (ADR 0020).
    saved_brushes: BrushSettings,
}

impl SaveState {
    /// Opens a Map file, returning it with its Map.
    pub fn open(path: &Path) -> Result<(Self, Map), FileError> {
        let (file, map) = MapFile::open(path)?;
        let state = Self {
            saved_revision: file.saved_revision(),
            saved_export: map.export_settings.clone(),
            saved_brushes: map.brush_settings.clone(),
            file: Some(file),
        };
        Ok((state, map))
    }

    /// A Map never saved, recovered after a crash: it has unsaved changes until saved.
    pub fn recovered() -> Self {
        Self {
            file: None,
            saved_revision: u64::MAX,
            saved_export: ExportSettings::default(),
            saved_brushes: BrushSettings::default(),
        }
    }

    /// Whether the file had paint when it was opened, which was left out of the Map.
    pub fn dropped_paint(&self) -> bool {
        self.file.as_ref().is_some_and(MapFile::dropped_paint)
    }

    /// The open file's save generation, which its Recovery journal records.
    pub fn save_generation(&self) -> Option<Uuid> {
        self.file.as_ref().map(MapFile::save_generation)
    }

    /// Where the Map file is, once the Map has been saved or opened.
    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(MapFile::path)
    }

    /// The file name, or "Untitled" before the first save.
    pub fn name(&self) -> String {
        self.path()
            .and_then(Path::file_name)
            .map_or_else(|| "Untitled".into(), |name| name.to_string_lossy().into())
    }

    /// Whether `map` differs from what was last saved or opened: an edit since, or export or
    /// brush settings changed outside Commands.
    pub fn has_unsaved_changes(&self, map: &Map) -> bool {
        map.revision() != self.saved_revision
            || map.export_settings != self.saved_export
            || map.brush_settings != self.saved_brushes
    }

    /// Saves to the open file. Fails with `None` before the first save, which needs a path.
    pub fn save(&mut self, map: &Map, preview: Option<&[u8]>) -> Option<Result<(), FileError>> {
        let file = self.file.as_mut()?;
        Some(file.save(map, preview).map(|_| {
            self.saved_revision = map.revision();
            self.saved_export = map.export_settings.clone();
            self.saved_brushes = map.brush_settings.clone();
        }))
    }

    /// Saves a copy at `path` that becomes the open file.
    pub fn save_as(
        &mut self,
        path: &Path,
        map: &Map,
        preview: Option<&[u8]>,
    ) -> Result<(), FileError> {
        match &mut self.file {
            Some(file) => {
                file.save_as(path, map, preview)?;
            }
            None => {
                self.file = Some(MapFile::create(path, map, preview)?.0);
            }
        }
        self.saved_revision = map.revision();
        self.saved_export = map.export_settings.clone();
        self.saved_brushes = map.brush_settings.clone();
        Ok(())
    }
}

/// Adds the Map file extension unless the path already ends in it.
pub fn with_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|ext| ext == EXTENSION) {
        path
    } else {
        let mut name = path.into_os_string();
        name.push(".");
        name.push(EXTENSION);
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Canvas, DistanceUnit, Scale};

    fn map() -> Map {
        Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)))
    }

    #[test]
    fn changing_the_export_settings_marks_the_map_unsaved_until_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.ssmap");
        let mut map = map();
        let mut state = SaveState::default();
        state.save_as(&path, &map, None).unwrap();
        assert!(!state.has_unsaved_changes(&map));

        map.export_settings.transparent_background = true;
        assert!(state.has_unsaved_changes(&map));

        state.save(&map, None).unwrap().unwrap();
        assert!(!state.has_unsaved_changes(&map));
        let (reopened, loaded) = SaveState::open(&path).unwrap();
        assert_eq!(loaded.export_settings, map.export_settings);
        assert!(!reopened.has_unsaved_changes(&loaded));
    }

    #[test]
    fn setting_the_export_settings_back_clears_the_unsaved_mark() {
        let mut map = map();
        let state = SaveState::default();
        map.export_settings.transparent_background = true;
        assert!(state.has_unsaved_changes(&map));
        map.export_settings = ExportSettings::default();
        assert!(!state.has_unsaved_changes(&map));
    }

    #[test]
    fn changing_a_brush_setting_marks_the_map_unsaved_and_saving_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.ssmap");
        let mut map = map();
        let mut state = SaveState::default();
        state.save_as(&path, &map, None).unwrap();
        assert!(!state.has_unsaved_changes(&map));

        map.brush_settings.land_erase.size = 120.0;
        assert!(state.has_unsaved_changes(&map));
        // Not an Op: the revision is unchanged, so nothing reaches Undo or the journal.
        assert_eq!(map.revision(), 0);

        state.save(&map, None).unwrap().unwrap();
        assert!(!state.has_unsaved_changes(&map));
        let (reopened, loaded) = SaveState::open(&path).unwrap();
        assert_eq!(loaded.brush_settings.land_erase.size, 120.0);
        assert!(!reopened.has_unsaved_changes(&loaded));

        // Setting it back to what was saved clears the mark again.
        map.brush_settings.land_erase.size = 60.0;
        assert!(state.has_unsaved_changes(&map));
        map.brush_settings.land_erase.size = 120.0;
        assert!(!state.has_unsaved_changes(&map));
    }
}
