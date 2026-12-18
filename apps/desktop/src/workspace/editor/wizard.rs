//! The Landmass Wizard from the editor's side (#1166): its settings, the preview the Canvas
//! draws in place of the Map's land once a setting changes in the Wizard's panel, and the one Undo step
//! that replaces the land.
//!
//! The preview never touches the Map or its History. It is a copy of the Map in a Session of
//! its own, with the land replaced there, drawn by a scene of its own. A change of setting
//! undoes the copy's last replacement and makes the new one, so the scene redraws only the
//! land, as it would after an edit.

use starscript_core::RoughnessCache;
use starscript_core::land::{LandForm, LandmassWizard};
use starscript_session::{EditError, ReplacedLand};

use super::*;

/// The Wizard's Land slider, as a share of the area.
pub const WIZARD_LAND: std::ops::RangeInclusive<f64> = 0.05..=0.7;

/// What the Landmass Wizard makes: a Continent or an Island, how much land, how large its features, the seed, and the
/// board it fills.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WizardSettings {
    /// Whether the land runs off the edges or has water all around.
    pub form: LandForm,
    /// The share of the area that is land, within [`WIZARD_LAND`].
    pub land: f64,
    /// From 0 (many small Landmasses) to 1 (a few large ones).
    pub scale: f64,
    pub seed: u32,
    /// The Artboard to fill, or `None` for the Canvas.
    pub area: Option<Id>,
}

impl Default for WizardSettings {
    fn default() -> Self {
        Self {
            form: LandForm::default(),
            land: 0.3,
            scale: 0.5,
            seed: random_wizard_seed(),
            area: None,
        }
    }
}

/// A seed the dice picks: any `u32`.
pub fn random_wizard_seed() -> u32 {
    Id::new().as_uuid().as_u128() as u32
}

impl WizardSettings {
    /// The Wizard for `map`: the area is the Artboard's, or the Canvas's when the Artboard is
    /// gone.
    pub fn wizard(&self, map: &Map) -> LandmassWizard {
        let area = self
            .area
            .and_then(|id| map.board(id))
            .map_or_else(|| map.canvas().rect(), |board| board.canvas.rect());
        self.wizard_over(area)
    }

    /// The Wizard filling `area`, whatever the settings' own area is.
    pub(crate) fn wizard_over(&self, area: Rect) -> LandmassWizard {
        LandmassWizard {
            form: self.form,
            land: self.land.clamp(*WIZARD_LAND.start(), *WIZARD_LAND.end()),
            scale: self.scale.clamp(0.0, 1.0),
            seed: self.seed,
            area,
        }
    }

    /// What the Feature size field shows for `scale`.
    pub fn feature_name(scale: f64) -> &'static str {
        if scale < 1.0 / 3.0 {
            "Small"
        } else if scale < 2.0 / 3.0 {
            "Medium"
        } else {
            "Large"
        }
    }
}

/// What the preview shows: how many Landmasses the Wizard makes, and how many it replaces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WizardSummary {
    pub made: usize,
    pub replaced: usize,
}

/// The Map as it would be with the Wizard's land, and what draws it.
pub(super) struct WizardPreview {
    /// The settings the land was made from.
    settings: WizardSettings,
    /// The Editor's Map revision the copy was taken at.
    base: u64,
    /// The copy, with the land replaced.
    session: Session,
    /// Whether the copy holds a replacement, which the next setting undoes first.
    has_step: bool,
    /// Why the land can't be replaced, if it can't: the copy then shows the Map's land.
    blocked: Option<String>,
    outlines: Vec<MultiPolygon>,
    summary: WizardSummary,
    scene: MapScene,
}

impl WizardPreview {
    /// What the Canvas draws for the copy.
    pub(super) fn content(&mut self, roughness: &mut RoughnessCache) -> Content {
        self.scene.content(self.session.map(), roughness)
    }

    /// Says which part of the Canvas is on screen; see [`MapScene::set_view`].
    pub(super) fn set_view(&mut self, view: Option<Rect>) {
        self.scene.set_view(view);
    }
}

impl Editor {
    /// Draws the land `settings` make in place of the Map's on the Canvas from now on, until
    /// [`Editor::end_wizard_preview`]. Changes neither the Map nor its History. Returns what
    /// the land would be.
    pub fn preview_wizard(&mut self, settings: &WizardSettings) -> WizardSummary {
        let revision = self.session.map().revision();
        let preview = match self.wizard_preview.take() {
            Some(preview) if preview.base == revision => {
                if preview.settings == *settings {
                    let summary = preview.summary;
                    self.wizard_preview = Some(preview);
                    return summary;
                }
                preview
            }
            // The Map changed under the preview (or there is none yet): start a new copy.
            _ => self.new_wizard_preview(),
        };
        let preview = self.wizard_preview.insert(preview);
        if std::mem::take(&mut preview.has_step) {
            // Undoing the copy's own step fails only if it has none, and it has.
            let _ = preview.session.undo();
        }
        let map = preview.session.map();
        let outlines = settings.wizard(map).generate();
        let replaced = ReplacedLand::of(map).landmasses.len();
        // The copy is a Map like any other, so it refuses (a locked Landmass) what the Map would.
        let result = preview.session.replace_land(&outlines);
        preview.has_step = matches!(result, Ok(Some(_)));
        preview.summary = WizardSummary {
            made: outlines.len(),
            replaced,
        };
        preview.outlines = outlines;
        preview.settings = *settings;
        let summary = preview.summary;
        let blocked = result.err().map(|err| match &err {
            EditError::Refused(refusal) => self
                .refusal_text(refusal)
                .unwrap_or_else(|| err.to_string()),
            _ => err.to_string(),
        });
        if let Some(preview) = &mut self.wizard_preview {
            preview.blocked = blocked;
        }
        summary
    }

    fn new_wizard_preview(&self) -> WizardPreview {
        let mut session = Session::new(self.session.map().clone());
        session.default_groups = self.session.default_groups;
        let mut scene = MapScene::new(Fonts::bundled());
        if let Some(repaint) = self.repaint.clone() {
            scene.compute_rings_in_background(move || repaint());
        }
        WizardPreview {
            // Not the settings of any land, so the caller makes some.
            settings: WizardSettings {
                land: f64::NAN,
                ..WizardSettings::default()
            },
            base: self.session.map().revision(),
            session,
            has_step: false,
            blocked: None,
            outlines: Vec::new(),
            summary: WizardSummary {
                made: 0,
                replaced: 0,
            },
            scene,
        }
    }

    /// Stops drawing the Wizard's land: the Canvas shows the Map again.
    pub fn end_wizard_preview(&mut self) {
        self.wizard_preview = None;
    }

    /// Whether the Canvas shows the Wizard's land in place of the Map's.
    pub fn wizard_previewing(&self) -> bool {
        self.wizard_preview.is_some()
    }

    /// What the Wizard's preview shows, while it shows new land.
    pub fn wizard_summary(&self) -> Option<WizardSummary> {
        self.wizard_preview
            .as_ref()
            .filter(|preview| preview.blocked.is_none())
            .map(|preview| preview.summary)
    }

    /// Why the Map's land can't be replaced, such as a locked Landmass, while the Wizard
    /// previews. The Canvas then keeps showing the Map's land.
    pub fn wizard_blocked(&self) -> Option<&str> {
        self.wizard_preview.as_ref()?.blocked.as_deref()
    }

    /// The Map the Canvas shows while the Wizard's land is previewed.
    #[cfg(test)]
    pub(crate) fn wizard_preview_map(&self) -> Option<&Map> {
        self.wizard_preview
            .as_ref()
            .map(|preview| preview.session.map())
    }

    /// Replaces the Map's land with the land `settings` make, as one Undo step, "Generate
    /// Landmasses" (see [`Session::replace_land`]). Returns whether the Map changed.
    pub fn apply_wizard(&mut self, settings: &WizardSettings) -> bool {
        let outlines = match &self.wizard_preview {
            Some(preview)
                if preview.settings == *settings
                    && preview.base == self.session.map().revision() =>
            {
                preview.outlines.clone()
            }
            _ => settings.wizard(self.session.map()).generate(),
        };
        let result = self.session.replace_land(&outlines);
        self.stepped(result, true, false).flatten().is_some()
    }
}
