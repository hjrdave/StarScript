//! Helpers the Session tests share: building a Map through Commands, as a CLI would.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use starscript_core::{
    Canvas, Command, DistanceUnit, Id, Label, Map, MultiPolygon, Polygon, Rect, Scale, Stamp,
};
use starscript_session::{Measure, Session};

/// A Session on an empty `width` by `height` Map.
pub(crate) fn session(width: u32, height: u32) -> Session {
    Session::new(Map::new(Canvas::new(
        width,
        height,
        Scale::new(1.0, DistanceUnit::Miles),
    )))
}

/// An axis-aligned rectangle outline.
pub(crate) fn rect(x: f64, y: f64, w: f64, h: f64) -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
        holes: Vec::new(),
    }])
}

/// Runs `command` as its own Undo step, keeping the Selection.
pub(crate) fn run(session: &mut Session, command: Command) {
    let selection = session.selection().to_vec();
    session.run(&command, selection).unwrap();
}

/// A top-level Group.
pub(crate) fn group(session: &mut Session) -> Id {
    let id = Id::new();
    run(
        session,
        Command::CreateEmptyGroup {
            id,
            parent: None,
            index: None,
            name: "Group".into(),
        },
    );
    id
}

/// A Landmass at `geometry` in `group`, not pinned, so it can move.
pub(crate) fn land(session: &mut Session, group: Id, geometry: MultiPolygon) -> Id {
    let id = Id::new();
    run(
        session,
        Command::CreateLandmass {
            id,
            parent: Some(group),
            index: None,
            geometry,
            fill: None,
        },
    );
    run(session, Command::SetMoveLocked { id, locked: false });
    id
}

/// A Label at `at` in `group`.
pub(crate) fn label(session: &mut Session, group: Id, at: [f64; 2]) -> Id {
    let id = Id::new();
    let label = Label {
        text: "Port Ash".into(),
        position: at,
        ..Label::default()
    };
    run(
        session,
        Command::CreateLabel {
            id,
            parent: Some(group),
            index: None,
            label: Box::new(label),
        },
    );
    id
}

/// A Stamp at `[x, y]` in `group`.
pub(crate) fn stamp(session: &mut Session, group: Id, x: f64, y: f64) -> Id {
    let id = Id::new();
    run(
        session,
        Command::CreateStamp {
            id,
            parent: Some(group),
            index: None,
            stamp: Box::new(Stamp::new("pack/asset".parse().unwrap(), [x, y])),
        },
    );
    id
}

/// Measures every Label as a 40 by 10 box centered on its position, and Stamps not at all,
/// standing in for shaped text.
pub(crate) struct Boxes;

impl Measure for Boxes {
    fn measure(&mut self, map: &Map, id: Id) -> Option<Rect> {
        let [x, y] = map.resolved_label(id)?.position;
        Some(Rect {
            min: [x - 20.0, y - 5.0],
            max: [x + 20.0, y + 5.0],
        })
    }
}

/// The box around the Object `id`, as [`Boxes`] and its outline give it.
pub(crate) fn bounds(session: &Session, id: Id) -> Rect {
    if let Some(rect) = Boxes.measure(session.map(), id) {
        return rect;
    }
    let Some(starscript_core::Node::Object(object)) = session.map().node(id) else {
        panic!("an Object");
    };
    let points = &object.kind.geometry().expect("an outline").0[0].exterior;
    let mut rect = Rect {
        min: points[0],
        max: points[0],
    };
    for &[x, y] in points {
        rect.min = [rect.min[0].min(x), rect.min[1].min(y)];
        rect.max = [rect.max[0].max(x), rect.max[1].max(y)];
    }
    rect
}
