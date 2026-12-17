//! The Landmass Wizard's edit: the Map's land replaced by generated Landmasses, as one Undo
//! step. Rivers, Stamps and Labels stay as they are.

use starscript_core::land::{intersects, wizard_command};
use starscript_core::{Command, Id, Map, MultiPolygon, Node, ObjectKind};

use crate::step::run_step;
use crate::{EditError, Session};

/// The name of the Group the generated Landmasses go into.
pub const GENERATED_LAND: &str = "Generated land";

/// The name of the Undo step that replaces the land.
pub const GENERATE_LANDMASSES: &str = "Generate Landmasses";

/// What replacing the land deletes: every Landmass on the Map, and the Lakes over them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplacedLand {
    /// Every Landmass, in id order.
    pub landmasses: Vec<Id>,
    /// Every Lake that overlaps one of `landmasses`, in id order.
    pub lakes: Vec<Id>,
}

impl ReplacedLand {
    /// The Landmasses on `map` and the Lakes in them.
    pub fn of(map: &Map) -> Self {
        let mut landmasses = Vec::new();
        let mut lakes = Vec::new();
        for id in map.ids() {
            if let Some(Node::Object(object)) = map.node(id) {
                match &object.kind {
                    ObjectKind::Landmass(landmass) => landmasses.push((id, &landmass.geometry)),
                    ObjectKind::Lake(lake) => lakes.push((id, &lake.geometry)),
                    _ => {}
                }
            }
        }
        let mut lakes: Vec<Id> = lakes
            .into_iter()
            .filter(|(_, lake)| landmasses.iter().any(|(_, land)| intersects(lake, land)))
            .map(|(id, _)| id)
            .collect();
        let mut landmasses: Vec<Id> = landmasses.into_iter().map(|(id, _)| id).collect();
        landmasses.sort_unstable();
        lakes.sort_unstable();
        Self { landmasses, lakes }
    }
}

impl Session {
    /// Replaces the Map's land with Landmasses of `outlines` (from
    /// [`LandmassWizard::generate`](starscript_core::land::LandmassWizard::generate)), as one
    /// Undo step named [`GENERATE_LANDMASSES`]: deletes every Landmass and the Lakes in them,
    /// with the Group of an earlier run when that leaves it empty, makes a Group named
    /// [`GENERATED_LAND`] at the bottom of the Group new land goes into, and adds the Landmasses
    /// to it. Returns the new Group, or `None` when `outlines` is empty and nothing changed.
    pub fn replace_land(&mut self, outlines: &[MultiPolygon]) -> Result<Option<Id>, EditError> {
        let group = Id::new();
        let Some(create) = wizard_command(outlines, Some(group), Id::new) else {
            return Ok(None);
        };
        let replaced = ReplacedLand::of(self.map());
        let deleted: Vec<Id> = replaced
            .landmasses
            .iter()
            .chain(&replaced.lakes)
            .copied()
            .collect();
        let parent = self
            .default_groups
            .land
            .filter(|&id| matches!(self.map().node(id), Some(Node::Group(_))));
        let emptied = self.emptied_by(&deleted, parent);
        let mut commands = Vec::new();
        for ids in [&deleted, &emptied] {
            if !ids.is_empty() {
                commands.push(Command::Delete { ids: ids.clone() });
            }
        }
        commands.push(Command::CreateEmptyGroup {
            id: group,
            parent,
            index: Some(0),
            name: GENERATED_LAND.to_owned(),
        });
        commands.push(create);
        let mut selection = self.selection().to_vec();
        selection.retain(|id| !deleted.contains(id) && !emptied.contains(id));
        run_step(self, GENERATE_LANDMASSES, commands, Some(selection))?;
        Ok(Some(group))
    }

    /// The Groups of earlier runs that deleting `deleted` leaves empty, so runs don't pile up
    /// Groups. Not `keep`, the Group new land goes into.
    fn emptied_by(&self, deleted: &[Id], keep: Option<Id>) -> Vec<Id> {
        let map = self.map();
        let mut groups: Vec<Id> = deleted.iter().filter_map(|&id| map.parent(id)).collect();
        groups.sort_unstable();
        groups.dedup();
        groups.retain(|&id| {
            Some(id) != keep
                && matches!(map.node(id), Some(Node::Group(group)) if group.name == GENERATED_LAND)
                && map
                    .children(Some(id))
                    .iter()
                    .all(|child| deleted.contains(child))
        });
        groups
    }
}
