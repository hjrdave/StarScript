//! The saved Map files open in tabs when the app last quit, so the next launch reopens them.
//! They are kept in the same storage as the recent files ([`crate::recent`]).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

const STORAGE_KEY: &str = "open_tabs";

/// The Map files open in tabs, in tab order, and which of them was showing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenTabs {
    /// The files, in tab order. Maps never saved have no file and are left out.
    pub paths: Vec<PathBuf>,
    /// The index in `paths` of the tab that was showing; `None` when the Home tab was.
    pub active: Option<usize>,
}

impl OpenTabs {
    /// The tabs stored by [`Self::store`], or `None` when there are none or they can't be read.
    pub(crate) fn load(storage: Option<&dyn eframe::Storage>) -> Option<Self> {
        storage
            .and_then(|storage| storage.get_string(STORAGE_KEY))
            .and_then(|json| serde_json::from_str(&json).ok())
    }

    pub(crate) fn store(&self, storage: &mut dyn eframe::Storage) {
        // Paths that aren't valid UTF-8 can't be serialised, so they aren't remembered.
        let active = self.active.and_then(|i| self.paths.get(i));
        let paths: Vec<PathBuf> = self
            .paths
            .iter()
            .filter(|path| path.to_str().is_some())
            .cloned()
            .collect();
        let tabs = Self {
            active: active.and_then(|wanted| paths.iter().position(|path| path == wanted)),
            paths,
        };
        match serde_json::to_string(&tabs) {
            Ok(json) => storage.set_string(STORAGE_KEY, json),
            Err(err) => eprintln!("could not store the open tabs: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::Storage as _;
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
    fn stored_tabs_load_back() {
        let tabs = OpenTabs {
            paths: vec!["/maps/a.ssmap".into(), "/maps/b.ssmap".into()],
            active: Some(1),
        };
        let mut storage = MemoryStorage::default();
        tabs.store(&mut storage);
        assert_eq!(OpenTabs::load(Some(&storage)), Some(tabs));
    }

    #[test]
    fn nothing_stored_or_unreadable_loads_as_none() {
        let mut storage = MemoryStorage::default();
        assert_eq!(OpenTabs::load(Some(&storage)), None);
        assert_eq!(OpenTabs::load(None), None);
        storage.set_string(STORAGE_KEY, "not json".into());
        assert_eq!(OpenTabs::load(Some(&storage)), None);
    }

    #[cfg(unix)]
    #[test]
    fn store_skips_non_utf8_paths_and_keeps_the_active_one() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let tabs = OpenTabs {
            paths: vec![
                PathBuf::from(OsStr::from_bytes(b"/maps/bad\xff.ssmap")),
                "/maps/ok.ssmap".into(),
            ],
            active: Some(1),
        };
        let mut storage = MemoryStorage::default();
        tabs.store(&mut storage);
        assert_eq!(
            OpenTabs::load(Some(&storage)),
            Some(OpenTabs {
                paths: vec!["/maps/ok.ssmap".into()],
                active: Some(0),
            })
        );
    }
}
