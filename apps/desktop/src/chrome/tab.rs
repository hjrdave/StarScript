//! One open Map and everything about it that is per Map: its editor, file, view and UI state.
//!
//! [`DesktopApp`](crate::DesktopApp) holds a list of `MapTab`s and routes through the active
//! one. A `MapTab` needs no window: it can be built, opened from a file and driven with
//! Commands in a plain test.
//!
//! # Canvas renderer with several tabs
//!
//! `canvas_view::install` creates one `CanvasRenderer` for the whole run. The renderer owns GPU
//! pipelines and the sprite atlas, which do not depend on the Map and are expensive, while a
//! `TessellationCache` holds tessellated geometry keyed by Object, which is only valid for one
//! Map. So **there is one renderer and each tab has its own `TessellationCache`**, created with
//! the tab and dropped with it. Each frame the active tab's cache is handed to the renderer
//! (`CanvasRenderer::use_tessellation_cache`), so switching back to a fully built Map only
//! merges its cached meshes again and tessellates nothing.
//!
//! Background work **keeps going** when a tab is not active: the tessellation and roughness
//! workers own their threads and finish into the tab's own caches. What pauses is only the
//! starting of further work, which the active tab's frame does; it resumes on return.

use std::path::{Path, PathBuf};

use starscript_core::file::FileError;
use starscript_core::{Canvas, DistanceUnit, Map, Scale};
use starscript_render::TessellationCache;

use crate::app::{Pending, RecoveryPrompt};
use crate::asset_browser::AssetBrowser;
use crate::board_list::BoardList;
use crate::canvas_view::CanvasView;
use crate::editor::Editor;
use crate::label_styles::LabelStylesPanel;
use crate::landmass_wizard::LandmassWizardPanel;
use crate::layer_tree::LayerTree;
use crate::properties::PropertiesPanel;
use crate::recovery::Recovery;
use starscript_session::SaveState;

pub struct MapTab {
    pub(crate) editor: Editor,
    pub(crate) document: SaveState,
    pub(crate) layer_tree: LayerTree,
    /// The Assets section of the sidebar: its search and filters.
    pub(crate) asset_browser: AssetBrowser,
    /// The Artboards section of the sidebar.
    pub(crate) board_list: BoardList,
    pub(crate) properties: PropertiesPanel,
    /// The Landmass Wizard section of the sidebar: its settings.
    pub(crate) landmass_wizard: LandmassWizardPanel,
    pub(crate) label_styles: LabelStylesPanel,
    pub(crate) canvas_view: CanvasView,
    pub(crate) recovery: Recovery,
    /// A Recovery journal left by a crash, awaiting the user's decision.
    pub(crate) recovery_prompt: Option<RecoveryPrompt>,
    /// What to do once the user decides what to do with this Map's unsaved changes.
    pub(crate) pending: Option<Pending>,
    /// The folder of the last export, for Re-export when the Map has no file yet.
    pub(crate) export_directory: Option<PathBuf>,
    /// While quitting: the user has already decided about this tab's unsaved changes.
    pub(crate) quit_decided: bool,
    /// Close Other Tabs or Close Tabs to the Right is to close this tab once the tabs before
    /// it are closed.
    pub(crate) close_queued: bool,
    /// A new tab that shows the start page: no Map has been opened or created in it yet. Its
    /// editor holds a placeholder Map that is never shown or saved.
    pub(crate) blank: bool,
}

impl MapTab {
    /// A tab showing `map` as a Map never saved. `cache` is this tab's tessellation cache.
    pub fn new(map: Map, cache: Option<TessellationCache>, recovery: Recovery) -> Self {
        Self {
            editor: Editor::new(map),
            document: SaveState::default(),
            layer_tree: LayerTree::default(),
            asset_browser: AssetBrowser::default(),
            board_list: BoardList::default(),
            properties: PropertiesPanel::default(),
            landmass_wizard: LandmassWizardPanel::default(),
            label_styles: LabelStylesPanel::default(),
            canvas_view: CanvasView::new(cache),
            recovery,
            recovery_prompt: None,
            pending: None,
            export_directory: None,
            quit_decided: false,
            close_queued: false,
            blank: false,
        }
    }

    /// A new tab showing the start page, with nothing in it to save.
    pub fn blank(cache: Option<TessellationCache>, recovery: Recovery) -> Self {
        let canvas = Canvas::new(1, 1, Scale::new(1.0, DistanceUnit::Miles));
        let mut tab = Self::new(Map::new(canvas), cache, recovery);
        tab.blank = true;
        tab
    }

    /// Whether this tab is still the start page.
    pub fn is_blank(&self) -> bool {
        self.blank
    }

    /// The name on the tab: "New Tab" until a Map is opened or created in it.
    pub fn name(&self) -> String {
        if self.blank {
            "New Tab".into()
        } else {
            self.document.name()
        }
    }

    /// A tab showing the Map file at `path`.
    pub fn open(
        path: &Path,
        cache: Option<TessellationCache>,
        recovery: Recovery,
    ) -> Result<Self, FileError> {
        let (document, map) = SaveState::open(path)?;
        let mut tab = Self::new(map, cache, recovery);
        tab.document = document;
        Ok(tab)
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// What the Landmass Wizard's panel is set to.
    pub fn wizard_settings(&self) -> crate::editor::WizardSettings {
        self.landmass_wizard.settings
    }

    /// Replaces the Map's land with the Landmass Wizard's. The preview ends, so the Canvas shows
    /// the Map, which now has that land.
    pub(crate) fn apply_wizard(&mut self) {
        self.editor.apply_wizard(&self.landmass_wizard.settings);
        self.editor.end_wizard_preview();
    }

    pub fn document(&self) -> &SaveState {
        &self.document
    }

    pub fn has_unsaved_changes(&self) -> bool {
        !self.blank && self.document.has_unsaved_changes(self.editor.map())
    }

    /// The Recovery journal being written for this tab's Map, once there is one.
    pub fn recovery_journal(&self) -> Option<&Path> {
        self.recovery.journal_path()
    }

    /// This tab's tessellation cache; `None` without a wgpu device.
    pub fn tessellation_cache(&self) -> Option<&TessellationCache> {
        self.canvas_view.cache()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Canvas, Command, DistanceUnit, Id, Scale};

    #[test]
    fn a_tab_opens_a_map_and_tracks_unsaved_changes_without_a_window() {
        let dir = std::env::temp_dir().join(format!("starscript-tab-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Isle.ssmap");
        let canvas = Canvas::new(400, 300, Scale::new(1.0, DistanceUnit::Miles));
        let mut tab = MapTab::new(Map::new(canvas), None, Recovery::new(None));
        tab.document.save_as(&path, tab.editor.map(), None).unwrap();

        let mut tab = MapTab::open(&path, None, Recovery::new(None)).unwrap();
        assert_eq!(tab.document().name(), "Isle.ssmap");
        assert!(!tab.has_unsaved_changes());
        let groups = tab.editor().map().children(None).len();
        assert!(
            tab.editor
                .run(Command::CreateEmptyGroup {
                    id: Id::new(),
                    parent: None,
                    index: None,
                    name: "Roads".into(),
                })
                .is_ok()
        );
        assert_eq!(tab.editor().map().children(None).len(), groups + 1);
        assert!(tab.has_unsaved_changes());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
