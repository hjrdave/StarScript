//! The session's "new Object" settings: what the Land Brush gives each Landmass it creates
//! while nothing is selected, and what the Water Brush gives each new Lake and River (#1005).
//! Kept per Editor for the session, not saved with the Map, and changed without an Undo step.

use starscript_core::{Color, Command, FillStyle, Id, Lake, Map, Roughness, ShoreKind, ShoreStyle};

use super::Editor;

/// What kind of Object a draft is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DraftKind {
    /// A Landmass, made by the Land Brush.
    Landmass,
    /// A Lake, made by the Water Brush.
    Lake,
    /// A River, drawn by the Water Brush in River mode.
    River,
}

impl DraftKind {
    /// The fill a new Object of this kind gets when the draft sets none.
    pub fn default_fill(self, map: &Map) -> Color {
        match self {
            DraftKind::Landmass => map.defaults().land_fill,
            DraftKind::Lake => map.defaults().lake_fill,
            DraftKind::River => Lake::DEEP_FILL,
        }
    }

    /// Which Map default Shore style a new Object of this kind follows.
    pub fn shore_kind(self) -> ShoreKind {
        match self {
            DraftKind::Landmass => ShoreKind::Landmass,
            DraftKind::Lake | DraftKind::River => ShoreKind::Lake,
        }
    }
}

/// The look a tool gives a new Object. Each `None` follows the Map default.
#[derive(Clone, Debug, PartialEq)]
pub struct NewObject {
    /// A fresh id never on the Map: the Properties panel's draft target, so its edits come
    /// back here instead of to the Map. Private, so it is never swapped for an id on the Map.
    id: Id,
    /// What the draft is for.
    kind: DraftKind,
    /// The fill color.
    pub fill: Option<Color>,
    /// How the fill is drawn (Landmasses only).
    pub fill_style: Option<FillStyle>,
    /// The Roughness (Landmasses and Lakes).
    pub roughness: Option<Roughness>,
    /// The Shore style.
    pub shore: Option<ShoreStyle>,
}

impl NewObject {
    /// An empty draft for `kind`, which follows every Map default.
    pub fn new(kind: DraftKind) -> Self {
        Self {
            id: Id::new(),
            kind,
            fill: None,
            fill_style: None,
            roughness: None,
            shore: None,
        }
    }

    /// The draft's id, never on the Map: aim a Command at it to change the draft.
    pub fn id(&self) -> Id {
        self.id
    }

    /// What the draft is for.
    pub fn kind(&self) -> DraftKind {
        self.kind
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

    /// Writes a Command [`NewObject::takes`] into the draft.
    fn absorb(&mut self, command: &Command) {
        match command {
            Command::SetFill { fill, .. } => self.fill = Some(*fill),
            Command::SetFillStyle { style, .. } => self.fill_style = style.clone(),
            Command::SetRoughness { roughness, .. } => self.roughness = roughness.clone(),
            Command::SetShore { shore, .. } => self.shore = shore.clone(),
            _ => {}
        }
    }

    /// The Commands that give the new Object `id` the draft's Fill style, Roughness and Shore
    /// style: one for each that is set. The fill goes in the Command that creates it.
    pub(super) fn settings_for(&self, id: Id) -> Vec<Command> {
        let mut settings = Vec::new();
        if let Some(style) = &self.fill_style {
            settings.push(Command::SetFillStyle {
                ids: vec![id],
                style: Some(style.clone()),
            });
        }
        if let Some(roughness) = &self.roughness {
            settings.push(Command::SetRoughness {
                ids: vec![id],
                roughness: Some(roughness.clone()),
            });
        }
        if let Some(shore) = &self.shore {
            settings.push(Command::SetShore {
                ids: vec![id],
                shore: Some(shore.clone()),
            });
        }
        settings
    }
}

/// The session's three drafts, one per kind of Object a brush makes.
#[derive(Clone, Debug)]
pub(super) struct Drafts {
    landmass: NewObject,
    lake: NewObject,
    river: NewObject,
}

impl Default for Drafts {
    fn default() -> Self {
        Self {
            landmass: NewObject::new(DraftKind::Landmass),
            lake: NewObject::new(DraftKind::Lake),
            river: NewObject::new(DraftKind::River),
        }
    }
}

impl Drafts {
    fn of(&self, kind: DraftKind) -> &NewObject {
        match kind {
            DraftKind::Landmass => &self.landmass,
            DraftKind::Lake => &self.lake,
            DraftKind::River => &self.river,
        }
    }

    fn of_mut(&mut self, kind: DraftKind) -> &mut NewObject {
        match kind {
            DraftKind::Landmass => &mut self.landmass,
            DraftKind::Lake => &mut self.lake,
            DraftKind::River => &mut self.river,
        }
    }

    fn all_mut(&mut self) -> [&mut NewObject; 3] {
        [&mut self.landmass, &mut self.lake, &mut self.river]
    }
}

impl Editor {
    /// The session's "new Landmass" settings.
    pub fn new_landmass(&self) -> &NewObject {
        self.drafts.of(DraftKind::Landmass)
    }

    /// The session's "new Landmass" settings, to change. Not part of the Map: no Undo step.
    pub fn new_landmass_mut(&mut self) -> &mut NewObject {
        self.drafts.of_mut(DraftKind::Landmass)
    }

    /// The session's settings for new Objects of `kind`.
    pub fn new_object(&self, kind: DraftKind) -> &NewObject {
        self.drafts.of(kind)
    }

    /// The session's settings for new Objects of `kind`, to change. No Undo step.
    pub fn new_object_mut(&mut self, kind: DraftKind) -> &mut NewObject {
        self.drafts.of_mut(kind)
    }

    /// The draft whose id is `id`, if it is one: ids never on the Map.
    pub fn draft(&self, id: Id) -> Option<&NewObject> {
        [DraftKind::Landmass, DraftKind::Lake, DraftKind::River]
            .into_iter()
            .map(|kind| self.drafts.of(kind))
            .find(|draft| draft.id == id)
    }

    /// Takes `commands` into a draft when every one is a SetFill, SetFillStyle, SetRoughness
    /// or SetShore aimed at that draft's id alone, and returns true. Otherwise changes nothing
    /// and returns false, so the caller runs them on the Map.
    pub fn edit_draft(&mut self, commands: &[Command]) -> bool {
        let Some(draft) = self
            .drafts
            .all_mut()
            .into_iter()
            .find(|draft| !commands.is_empty() && commands.iter().all(|c| draft.takes(c)))
        else {
            return false;
        };
        for command in commands {
            draft.absorb(command);
        }
        true
    }
}
