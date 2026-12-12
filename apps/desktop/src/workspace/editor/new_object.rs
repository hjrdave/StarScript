//! The Editor's view of the Session's "new Object" settings (#1005): what the Land Brush gives
//! each Landmass it creates while nothing is selected, and what the Water Brush gives each new
//! Lake and River. They live in `starscript_session` so a CLI or agent gets the same defaults.

use starscript_core::{Command, Id};
use starscript_session::{DraftKind, NewObject};

use super::Editor;

impl Editor {
    /// The session's "new Landmass" settings.
    pub fn new_landmass(&self) -> &NewObject {
        self.session.new_object(DraftKind::Landmass)
    }

    /// The session's "new Landmass" settings, to change. Not part of the Map: no Undo step.
    pub fn new_landmass_mut(&mut self) -> &mut NewObject {
        self.session.new_object_mut(DraftKind::Landmass)
    }

    /// The session's settings for new Objects of `kind`.
    pub fn new_object(&self, kind: DraftKind) -> &NewObject {
        self.session.new_object(kind)
    }

    /// The session's settings for new Objects of `kind`, to change. No Undo step.
    pub fn new_object_mut(&mut self, kind: DraftKind) -> &mut NewObject {
        self.session.new_object_mut(kind)
    }

    /// The draft whose id is `id`, if it is one: ids never on the Map.
    pub fn draft(&self, id: Id) -> Option<&NewObject> {
        self.session.draft(id)
    }

    /// Takes `commands` into a draft when every one is a SetFill, SetFillStyle, SetRoughness
    /// or SetShore aimed at that draft's id alone, and returns true. Otherwise changes nothing
    /// and returns false, so the caller runs them on the Map.
    pub fn edit_draft(&mut self, commands: &[Command]) -> bool {
        self.session.edit_draft(commands)
    }
}
