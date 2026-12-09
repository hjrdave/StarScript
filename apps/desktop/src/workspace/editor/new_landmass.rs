//! The session's "new Landmass" settings: what the Land Brush gives each Landmass it creates
//! while nothing is selected. Kept per Editor for the session, not saved with the Map, and
//! changed without an Undo step.

use starscript_core::{Color, Command, FillStyle, Id, Roughness, ShoreStyle};

use super::Editor;

/// The look the Land Brush gives a new Landmass. Each `None` follows the Map default.
#[derive(Clone, Debug, PartialEq)]
pub struct NewLandmass {
    /// A fresh id never on the Map: the Properties panel's draft target, so its edits come
    /// back here instead of to the Map. Private, so it is never swapped for an id on the Map.
    id: Id,
    /// The fill colour.
    pub fill: Option<Color>,
    /// How the fill is drawn.
    pub fill_style: Option<FillStyle>,
    /// The Roughness.
    pub roughness: Option<Roughness>,
    /// The Shore style.
    pub shore: Option<ShoreStyle>,
}

impl Default for NewLandmass {
    fn default() -> Self {
        Self {
            id: Id::new(),
            fill: None,
            fill_style: None,
            roughness: None,
            shore: None,
        }
    }
}

impl NewLandmass {
    /// The draft's id, never on the Map: aim a Command at it to change the draft.
    pub fn id(&self) -> Id {
        self.id
    }

    /// Whether `command` is a change this draft takes: SetFill, SetFillStyle, SetRoughness or
    /// SetShore aimed at the draft's id alone.
    fn takes(&self, command: &Command) -> bool {
        let ids = match command {
            Command::SetFill { ids, .. }
            | Command::SetFillStyle { ids, .. }
            | Command::SetRoughness { ids, .. }
            | Command::SetShore { ids, .. } => ids,
            _ => return false,
        };
        ids.as_slice() == [self.id]
    }

    /// Writes a Command [`NewLandmass::takes`] into the draft.
    fn absorb(&mut self, command: &Command) {
        match command {
            Command::SetFill { fill, .. } => self.fill = Some(*fill),
            Command::SetFillStyle { style, .. } => self.fill_style = style.clone(),
            Command::SetRoughness { roughness, .. } => self.roughness = roughness.clone(),
            Command::SetShore { shore, .. } => self.shore = shore.clone(),
            _ => {}
        }
    }
}

impl Editor {
    /// The session's "new Landmass" settings.
    pub fn new_landmass(&self) -> &NewLandmass {
        &self.new_landmass
    }

    /// The session's "new Landmass" settings, to change. Not part of the Map: no Undo step.
    pub fn new_landmass_mut(&mut self) -> &mut NewLandmass {
        &mut self.new_landmass
    }

    /// Takes `commands` into the "new Landmass" settings when every one is a SetFill,
    /// SetFillStyle, SetRoughness or SetShore aimed at the draft's id alone, and returns
    /// true. Otherwise changes nothing and returns false, so the caller runs them on the Map.
    pub fn edit_new_landmass(&mut self, commands: &[Command]) -> bool {
        if commands.is_empty() || !commands.iter().all(|c| self.new_landmass.takes(c)) {
            return false;
        }
        for command in commands {
            self.new_landmass.absorb(command);
        }
        true
    }
}
