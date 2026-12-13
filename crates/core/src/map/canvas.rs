//! Canvas, boards and scale: the drawing area of a Map and the Map's queries on it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::Map;
use crate::background::Background;
use crate::extra::Extra;
use crate::geometry::{Point, Rect};
use crate::id::Id;
use crate::node::Membership;

/// The longest side a Canvas or Artboard can have, in Canvas units.
pub const MAX_CANVAS_SIDE: u32 = 1_000_000;

/// Whether a board `width` by `height` at `origin` is one Commands could make: each side 1 to
/// [`MAX_CANVAS_SIDE`] and the origin finite.
pub(crate) fn is_valid_board_rect(origin: Point, width: u32, height: u32) -> bool {
    (1..=MAX_CANVAS_SIDE).contains(&width)
        && (1..=MAX_CANVAS_SIDE).contains(&height)
        && origin.iter().all(|c| c.is_finite())
}

/// The bounded drawing area of a Map.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Canvas {
    /// Width in nominal pixels (Canvas units).
    pub width: u32,
    /// Height in nominal pixels (Canvas units).
    pub height: u32,
    /// The workspace position of the Canvas's top-left corner. Object positions are in
    /// workspace coordinates, so moving the origin (as when resizing from the left or top
    /// edge) never shifts an Object. Files saved before it existed have it at the workspace
    /// origin.
    #[serde(default, skip_serializing_if = "is_workspace_origin")]
    pub origin: Point,
    /// What one Canvas unit stands for in the real world.
    pub scale: Scale,
    /// The water color and texture behind the Objects. Files saved before it existed get
    /// the default.
    #[serde(default, skip_serializing_if = "Background::is_default")]
    pub background: Background,
    /// The name of the template the Map was made from, kept as it was then. Changing the
    /// background later does not change it. Maps not made from a template have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

fn is_workspace_origin(origin: &Point) -> bool {
    *origin == [0.0, 0.0]
}

impl Canvas {
    /// The Canvas rectangle in workspace coordinates.
    pub fn rect(&self) -> Rect {
        Rect {
            min: self.origin,
            max: [
                self.origin[0] + f64::from(self.width),
                self.origin[1] + f64::from(self.height),
            ],
        }
    }

    /// A Canvas `width` by `height` units at `scale`, at the workspace origin, with the default background and no template.
    pub fn new(width: u32, height: u32, scale: Scale) -> Self {
        Self {
            width,
            height,
            origin: [0.0, 0.0],
            scale,
            background: Background::default(),
            template: None,
            extra: Extra::new(),
        }
    }
}

/// One drawing area of a Map: the Canvas, or an Artboard. It has its own size, origin and
/// background. The real-world scale is one Map-wide setting, so the `scale` inside a board's
/// [`Canvas`] only mirrors the primary board's and is never read for an Artboard.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Board {
    /// The board's identity. Duplicate names are allowed, so this is what Objects refer to.
    pub id: Id,
    /// The name the user gave it. `None` shows as "Artboard N"; the primary board always
    /// shows as "Canvas" (see [`Map::board_label`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its size, origin and background.
    #[serde(flatten)]
    pub canvas: Canvas,
}

impl Board {
    /// The id of the primary board of a Map made with [`Map::new`] and of one migrated from a
    /// file saved before Artboards existed, so those load the same every time.
    pub const FIRST_ID: Id = Id::from_uuid(uuid::Uuid::from_u128(1));
}

/// How much real-world distance one Canvas unit stands for.
///
/// A scale in leagues is saved as the same distance in miles plus the optional `leagues`
/// (format 1.27), so an app from before leagues still opens the Map and reads it in miles.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(into = "ScaleWire", from = "ScaleWire")]
#[schemars(with = "ScaleWire")]
pub struct Scale {
    /// How many `unit`s one Canvas unit stands for.
    pub distance_per_unit: f64,
    /// The unit of distance.
    pub unit: DistanceUnit,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Scale {
    /// A scale where one Canvas unit is `distance_per_unit` of `unit`.
    pub fn new(distance_per_unit: f64, unit: DistanceUnit) -> Self {
        Self {
            distance_per_unit,
            unit,
            extra: Extra::new(),
        }
    }
}

/// A unit of real-world distance.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DistanceUnit {
    /// Miles.
    Miles,
    /// Kilometres.
    Kilometres,
    /// Leagues: one league is 3 miles.
    Leagues,
}

/// How many miles make a league.
pub(crate) const MILES_PER_LEAGUE: f64 = 3.0;

/// How many kilometres make a mile.
const KILOMETRES_PER_MILE: f64 = 1.609_344;

impl DistanceUnit {
    /// `distance` in this unit, given in `to`.
    pub fn convert(self, distance: f64, to: DistanceUnit) -> f64 {
        distance * self.in_miles() / to.in_miles()
    }

    /// Its short name: `mi`, `km` or `lea`.
    pub fn abbreviation(self) -> &'static str {
        match self {
            DistanceUnit::Miles => "mi",
            DistanceUnit::Kilometres => "km",
            DistanceUnit::Leagues => "lea",
        }
    }

    /// How many miles one of this unit is.
    fn in_miles(self) -> f64 {
        match self {
            DistanceUnit::Miles => 1.0,
            DistanceUnit::Kilometres => 1.0 / KILOMETRES_PER_MILE,
            DistanceUnit::Leagues => MILES_PER_LEAGUE,
        }
    }
}

/// How a [`Scale`] is written. A scale in leagues is written as miles with the `leagues`
/// beside it, so apps from before format 1.27 read it as miles. Reading takes `leagues` back
/// unless an older app has since changed the unit; if it changed only the distance in miles,
/// the leagues follow it. `unit: "leagues"` is read too, for Commands written by hand.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
struct ScaleWire {
    /// How many `unit`s one Canvas unit stands for.
    distance_per_unit: f64,
    /// The unit of distance.
    unit: DistanceUnit,
    /// For a scale in leagues: how many leagues one Canvas unit stands for. `unit` is then
    /// miles and `distance_per_unit` the same distance in miles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    leagues: Option<f64>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    extra: Extra,
}

impl From<Scale> for ScaleWire {
    fn from(scale: Scale) -> Self {
        let Scale {
            distance_per_unit,
            unit,
            extra,
        } = scale;
        match unit {
            DistanceUnit::Leagues => Self {
                distance_per_unit: distance_per_unit * MILES_PER_LEAGUE,
                unit: DistanceUnit::Miles,
                leagues: Some(distance_per_unit),
                extra,
            },
            _ => Self {
                distance_per_unit,
                unit,
                leagues: None,
                extra,
            },
        }
    }
}

impl From<ScaleWire> for Scale {
    fn from(wire: ScaleWire) -> Self {
        let ScaleWire {
            distance_per_unit,
            unit,
            leagues,
            extra,
        } = wire;
        let (distance_per_unit, unit) = match (unit, leagues) {
            (DistanceUnit::Miles, Some(leagues)) => {
                let miles = leagues * MILES_PER_LEAGUE;
                // Kept as written unless the miles were changed without it.
                let same = (miles - distance_per_unit).abs() <= 1e-9 * distance_per_unit.abs();
                let leagues = if same {
                    leagues
                } else {
                    distance_per_unit / MILES_PER_LEAGUE
                };
                (leagues, DistanceUnit::Leagues)
            }
            // Another unit was chosen since: `leagues` is stale.
            (unit, _) => (distance_per_unit, unit),
        };
        Self {
            distance_per_unit,
            unit,
            extra,
        }
    }
}

impl Map {
    /// The Canvas: the primary board's size, scale and background.
    #[allow(
        clippy::expect_used,
        reason = "the primary id is always one of the boards"
    )]
    pub fn canvas(&self) -> &Canvas {
        &self
            .board(self.primary)
            .expect("the primary board exists")
            .canvas
    }

    #[allow(
        clippy::expect_used,
        reason = "the primary id is always one of the boards"
    )]
    pub(crate) fn canvas_mut(&mut self) -> &mut Canvas {
        let primary = self.primary;
        &mut self
            .board_mut(primary)
            .expect("the primary board exists")
            .canvas
    }

    /// Every board in order, the primary (the Canvas) included.
    pub fn boards(&self) -> &[Board] {
        &self.boards
    }

    /// The id of the primary board, which is the Canvas.
    pub fn primary_board(&self) -> Id {
        self.primary
    }

    /// The board with id `id`, if it exists.
    pub fn board(&self, id: Id) -> Option<&Board> {
        self.boards.iter().find(|board| board.id == id)
    }

    pub(crate) fn board_mut(&mut self, id: Id) -> Option<&mut Board> {
        self.boards.iter_mut().find(|board| board.id == id)
    }

    /// The membership an Object has when it is dropped with its center at `point`: the topmost
    /// board that contains the point (a later board in the Map's order draws over an earlier
    /// one), the Canvas if that is the primary board, or none when no board does.
    pub fn membership_at(&self, point: Point) -> Membership {
        let inside = |rect: Rect| {
            (rect.min[0]..=rect.max[0]).contains(&point[0])
                && (rect.min[1]..=rect.max[1]).contains(&point[1])
        };
        match self
            .boards
            .iter()
            .rev()
            .find(|board| inside(board.canvas.rect()))
        {
            Some(board) if board.id == self.primary => Membership::Canvas,
            Some(board) => Membership::Board(board.id),
            None => Membership::OffCanvas,
        }
    }

    /// The name a board shows under: "Canvas" for the primary, otherwise its own name or
    /// "Artboard N", N counting the Artboards in order from 1. `None` for an unknown id.
    pub fn board_label(&self, id: Id) -> Option<String> {
        let board = self.board(id)?;
        if id == self.primary {
            return Some("Canvas".to_owned());
        }
        if let Some(name) = &board.name {
            return Some(name.clone());
        }
        let n = self
            .boards
            .iter()
            .filter(|b| b.id != self.primary)
            .position(|b| b.id == id)?;
        Some(format!("Artboard {}", n + 1))
    }

    /// Replaces the Canvas without a Command, so a test can set one up. Not for production code
    /// (ADR 0004).
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_canvas(&mut self, canvas: Canvas) {
        *self.canvas_mut() = canvas;
    }
}
