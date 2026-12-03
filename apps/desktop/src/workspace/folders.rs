//! The folders added to the Home tab, whose Map files it lists. They are kept in the same
//! storage as the recent files ([`crate::recent`]); the folders themselves are only read.

use std::path::{Path, PathBuf};

use crate::document;

const STORAGE_KEY: &str = "home_folders";

/// The most Map files listed from one folder. A scan reads only the folder's top level, but a
/// folder could still hold far more Maps than a list of cards is any use for.
pub(crate) const MAX_MAPS: usize = 1000;

/// The folders the user added to Home, in the order they were added.
#[derive(Default)]
pub(crate) struct MapFolders {
    paths: Vec<PathBuf>,
}

impl MapFolders {
    pub(crate) fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let paths = storage
            .and_then(|storage| storage.get_string(STORAGE_KEY))
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        Self { paths }
    }

    pub(crate) fn store(&self, storage: &mut dyn eframe::Storage) {
        // Paths that aren't valid UTF-8 can't be serialised, so they aren't remembered.
        let storable: Vec<&Path> = self
            .paths
            .iter()
            .map(PathBuf::as_path)
            .filter(|path| path.to_str().is_some())
            .collect();
        match serde_json::to_string(&storable) {
            Ok(json) => storage.set_string(STORAGE_KEY, json),
            Err(err) => eprintln!("could not store the Home folders: {err}"),
        }
    }

    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// Adds `folder` at the end, unless it is there already. Returns its index.
    pub(crate) fn add(&mut self, folder: &Path) -> usize {
        if let Some(index) = self.paths.iter().position(|known| known == folder) {
            return index;
        }
        self.paths.push(folder.to_path_buf());
        self.paths.len() - 1
    }

    /// Forgets `folder`. Returns the index it had.
    pub(crate) fn remove(&mut self, folder: &Path) -> Option<usize> {
        let index = self.paths.iter().position(|known| known == folder)?;
        self.paths.remove(index);
        Some(index)
    }
}

/// What a scan of a folder found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Scan {
    /// The folder is gone, or can't be read.
    Missing,
    /// Its Map files, by name, at most [`MAX_MAPS`] of them.
    Found(Vec<PathBuf>),
}

/// The Map files at the top level of `folder` (no subfolders): the files ending `.ssmap`,
/// by name. The paths are under the folder's canonical path, so they compare equal to the
/// same file opened another way.
pub(crate) fn scan(folder: &Path) -> Scan {
    let Ok(read) = std::fs::read_dir(folder) else {
        return Scan::Missing;
    };
    let base = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let mut maps: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .filter(|name| {
            let name = Path::new(name);
            // Hidden files, such as the "._" files macOS leaves on other disks, are not Maps.
            !name.to_string_lossy().starts_with('.')
                && name
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(document::EXTENSION))
        })
        .map(|name| base.join(name))
        .filter(|path| path.is_file())
        .take(MAX_MAPS)
        .collect();
    maps.sort();
    Scan::Found(maps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemoryStorage(HashMap<String, String>);

    impl eframe::Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn folders_are_remembered_once_each_in_the_order_added() {
        let mut folders = MapFolders::default();
        assert_eq!(folders.add(Path::new("/maps")), 0);
        assert_eq!(folders.add(Path::new("/more")), 1);
        assert_eq!(folders.add(Path::new("/maps")), 0);
        let mut storage = MemoryStorage::default();
        folders.store(&mut storage);
        let loaded = MapFolders::load(Some(&storage));
        assert_eq!(
            loaded.paths(),
            [PathBuf::from("/maps"), PathBuf::from("/more")]
        );
        assert!(MapFolders::load(None).paths().is_empty());
    }

    #[test]
    fn removing_a_folder_forgets_it_and_gives_its_index() {
        let mut folders = MapFolders::default();
        folders.add(Path::new("/maps"));
        folders.add(Path::new("/more"));
        assert_eq!(folders.remove(Path::new("/maps")), Some(0));
        assert_eq!(folders.remove(Path::new("/maps")), None);
        assert_eq!(folders.paths(), [PathBuf::from("/more")]);
    }

    #[test]
    fn a_scan_finds_the_map_files_at_the_top_level_only() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b.ssmap", "a.SSMAP", "notes.txt", ".hidden.ssmap"] {
            std::fs::write(dir.path().join(name), b"").unwrap();
        }
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/deep.ssmap"), b"").unwrap();
        // A folder named like a Map is not one.
        std::fs::create_dir(dir.path().join("folder.ssmap")).unwrap();
        let Scan::Found(maps) = scan(dir.path()) else {
            panic!("the folder is there");
        };
        let names: Vec<_> = maps
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.SSMAP", "b.ssmap"]);
        let base = std::fs::canonicalize(dir.path()).unwrap();
        assert!(
            maps.iter()
                .all(|path| path.parent() == Some(base.as_path()))
        );
    }

    #[test]
    fn a_folder_that_is_gone_scans_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(scan(&dir.path().join("gone")), Scan::Missing);
    }
}
