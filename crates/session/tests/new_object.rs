//! The Session's new-Object settings through its public API: what a CLI or MCP server gets
//! when it creates a Landmass, Lake or River.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, FillStyle, Grain, Id, Map, MultiPolygon, Node,
    ObjectKind, Polygon, River, RiverPoint, Roughness, Scale, ShoreStyle,
};
use starscript_session::{DraftKind, Session};

fn session() -> Session {
    Session::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )))
}

fn square() -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[10.0, 10.0], [40.0, 10.0], [40.0, 40.0], [10.0, 40.0]],
        holes: Vec::new(),
    }])
}

fn create_landmass(id: Id) -> Command {
    Command::CreateLandmass {
        id,
        parent: None,
        index: None,
        geometry: square(),
        fill: None,
    }
}

fn create_lake(id: Id) -> Command {
    Command::CreateLake {
        id,
        parent: None,
        index: None,
        geometry: square(),
        fill: None,
    }
}

fn create_river(id: Id) -> Command {
    Command::CreateRiver {
        id,
        parent: None,
        index: None,
        river: Box::new(River::new(vec![
            RiverPoint::new([10.0, 10.0], 4.0),
            RiverPoint::new([50.0, 50.0], 8.0),
        ])),
    }
}

fn kind_of(session: &Session, id: Id) -> ObjectKind {
    match session.map().node(id) {
        Some(Node::Object(object)) => object.kind.clone(),
        other => panic!("not an Object: {other:?}"),
    }
}

/// A Shore style unlike the Map default.
fn wide_shore(session: &Session) -> ShoreStyle {
    let mut shore = session.map().defaults().shore.clone();
    shore.outline.width += 3.0;
    shore
}

#[test]
fn a_fresh_draft_follows_every_map_default() {
    let session = session();
    for kind in [DraftKind::Landmass, DraftKind::Lake, DraftKind::River] {
        let draft = session.new_object(kind);
        assert_eq!(draft.kind(), kind);
        assert_eq!(draft.fill, None);
        assert_eq!(draft.fill_style, None);
        assert_eq!(draft.roughness, None);
        assert_eq!(draft.shore, None);
        assert!(session.map().node(draft.id()).is_none());
        assert_eq!(session.draft(draft.id()), Some(draft));
    }
    assert!(session.draft(Id::new()).is_none());
}

#[test]
fn draft_edits_change_the_draft_and_not_the_map() {
    let mut session = session();
    let group = Id::new();
    session
        .run(
            &Command::CreateEmptyGroup {
                id: group,
                parent: None,
                index: None,
                name: "Group".to_owned(),
            },
            vec![group],
        )
        .unwrap();
    let revision = session.map().revision();
    let draft = session.new_object(DraftKind::Landmass).id();
    let fill = Color::rgb(1, 2, 3);
    let roughness = Roughness::default();
    let shore = ShoreStyle::landmass_waves();
    assert!(session.edit_draft(&[
        Command::SetFill {
            ids: vec![draft],
            fill,
        },
        Command::SetFillStyle {
            ids: vec![draft],
            style: Some(FillStyle::FLAT),
        },
        Command::SetRoughness {
            ids: vec![draft],
            roughness: Some(roughness.clone()),
        },
        Command::SetShore {
            ids: vec![draft],
            shore: Some(shore.clone()),
        },
    ]));
    let new = session.new_object(DraftKind::Landmass);
    assert_eq!(new.fill, Some(fill));
    assert_eq!(new.fill_style, Some(FillStyle::FLAT));
    assert_eq!(new.roughness, Some(roughness));
    assert_eq!(new.shore, Some(shore));
    assert_eq!(session.map().revision(), revision);
    assert_eq!(session.undo_len(), 1);

    // `None` returns a field to the Map default.
    assert!(session.edit_draft(&[Command::SetShore {
        ids: vec![draft],
        shore: None,
    }]));
    assert_eq!(session.new_object(DraftKind::Landmass).shore, None);

    // Another id, more ids than the draft's, a mixed slice or another kind: not taken.
    let before = session.new_object(DraftKind::Landmass).clone();
    for commands in [
        vec![Command::SetFill {
            ids: vec![group],
            fill: Color::BLACK,
        }],
        vec![Command::SetFill {
            ids: vec![draft, group],
            fill: Color::BLACK,
        }],
        vec![
            Command::SetShore {
                ids: vec![draft],
                shore: None,
            },
            Command::SetRoughness {
                ids: vec![group],
                roughness: None,
            },
        ],
        vec![Command::SetDefaultRoughness {
            roughness: Roughness::default(),
        }],
        vec![],
    ] {
        assert!(!session.edit_draft(&commands));
        assert_eq!(session.new_object(DraftKind::Landmass), &before);
    }
    assert_eq!(session.map().revision(), revision);
}

#[test]
fn an_edit_aimed_at_one_draft_leaves_the_others_alone() {
    let mut session = session();
    let lake = session.new_object(DraftKind::Lake).id();
    let blue = Color::rgb(0, 0, 0xff);
    assert!(session.edit_draft(&[Command::SetFill {
        ids: vec![lake],
        fill: blue,
    }]));
    assert_eq!(session.new_object(DraftKind::Lake).fill, Some(blue));
    assert_eq!(session.new_object(DraftKind::Landmass).fill, None);
    assert_eq!(session.new_object(DraftKind::River).fill, None);
}

#[test]
fn a_created_landmass_takes_every_new_landmass_setting_in_one_undo_step() {
    let mut session = session();
    let shore = wide_shore(&session);
    let draft = session.new_object_mut(DraftKind::Landmass);
    draft.fill = Some(Color::rgb(0x12, 0x34, 0x56));
    draft.fill_style = Some(FillStyle {
        grain: Some(Grain::DEFAULT),
        ..FillStyle::FLAT
    });
    draft.roughness = Some(Roughness::new(4.0, 16.0, 7));
    draft.shore = Some(shore);
    let draft = draft.clone();

    let id = Id::new();
    session.create(create_landmass(id)).unwrap();
    let ObjectKind::Landmass(landmass) = kind_of(&session, id) else {
        panic!("not a Landmass");
    };
    assert_eq!(Some(landmass.fill), draft.fill);
    assert_eq!(landmass.fill_style, draft.fill_style);
    assert_eq!(landmass.roughness, draft.roughness);
    assert_eq!(landmass.shore, draft.shore);
    assert_eq!(session.selection(), [id]);
    assert_eq!(session.undo_len(), 1);
    assert_eq!(session.undo_label(), Some("Create Landmass"));
    assert_eq!(session.new_object(DraftKind::Landmass), &draft);

    assert!(session.undo().unwrap());
    assert!(!session.map().contains(id));
    assert!(session.selection().is_empty());
}

#[test]
fn with_no_new_landmass_settings_a_created_landmass_follows_the_map_defaults() {
    let mut session = session();
    let id = Id::new();
    session.create(create_landmass(id)).unwrap();
    let ObjectKind::Landmass(landmass) = kind_of(&session, id) else {
        panic!("not a Landmass");
    };
    assert_eq!(landmass.fill, session.map().defaults().land_fill);
    assert_eq!(landmass.fill_style, None);
    assert_eq!(landmass.roughness, None);
    assert_eq!(landmass.shore, None);
}

#[test]
fn a_created_lake_takes_the_new_lake_settings() {
    let mut session = session();
    let shore = wide_shore(&session);
    let fill = Color::rgb(0x20, 0x40, 0x80);
    let roughness = Roughness::new(4.0, 16.0, 7);
    let draft = session.new_object_mut(DraftKind::Lake);
    draft.fill = Some(fill);
    draft.roughness = Some(roughness.clone());
    draft.shore = Some(shore.clone());

    let id = Id::new();
    session.create(create_lake(id)).unwrap();
    let ObjectKind::Lake(lake) = kind_of(&session, id) else {
        panic!("not a Lake");
    };
    assert_eq!(lake.fill, fill);
    assert_eq!(lake.roughness, Some(roughness));
    assert_eq!(lake.shore, Some(shore));
    assert_eq!(session.undo_len(), 1);
}

#[test]
fn a_created_lake_with_no_settings_follows_the_map_defaults() {
    let mut session = session();
    let id = Id::new();
    session.create(create_lake(id)).unwrap();
    let ObjectKind::Lake(lake) = kind_of(&session, id) else {
        panic!("not a Lake");
    };
    assert_eq!(lake.fill, DraftKind::Lake.default_fill(session.map()));
    assert_eq!(lake.roughness, None);
    assert_eq!(lake.shore, None);
}

#[test]
fn a_created_river_takes_the_new_river_fill_and_shore() {
    let mut session = session();
    let shore = wide_shore(&session);
    let fill = Color::rgb(0x10, 0x20, 0x30);
    let draft = session.new_object_mut(DraftKind::River);
    draft.fill = Some(fill);
    draft.shore = Some(shore.clone());

    let id = Id::new();
    session.create(create_river(id)).unwrap();
    let ObjectKind::River(river) = kind_of(&session, id) else {
        panic!("not a River");
    };
    assert_eq!(river.fill(), fill);
    assert_eq!(river.shore(), Some(&shore));
    assert_eq!(session.selection(), [id]);
}

#[test]
fn a_created_river_with_no_settings_keeps_the_river_defaults() {
    let mut session = session();
    let id = Id::new();
    session.create(create_river(id)).unwrap();
    let ObjectKind::River(river) = kind_of(&session, id) else {
        panic!("not a River");
    };
    assert_eq!(river.fill(), DraftKind::River.default_fill(session.map()));
    assert_eq!(river.shore(), None);
}

#[test]
fn creating_inside_an_open_step_joins_it() {
    let mut session = session();
    session.new_object_mut(DraftKind::Landmass).roughness = Some(Roughness::default());
    session.begin_step("Paint Land").unwrap();
    let first = Id::new();
    let second = Id::new();
    session.create(create_landmass(first)).unwrap();
    session.create(create_lake(second)).unwrap();
    assert!(session.step_open());
    assert_eq!(session.selection(), [second]);
    session.commit_step().unwrap();

    assert_eq!(session.undo_len(), 1);
    assert_eq!(session.undo_label(), Some("Paint Land"));
    let ObjectKind::Landmass(landmass) = kind_of(&session, first) else {
        panic!("not a Landmass");
    };
    assert_eq!(landmass.roughness, Some(Roughness::default()));
}

#[test]
fn a_refused_create_changes_nothing() {
    let mut session = session();
    let id = Id::new();
    let refused = Command::CreateLandmass {
        id,
        parent: Some(Id::new()),
        index: None,
        geometry: square(),
        fill: None,
    };
    assert!(session.create(refused).is_err());
    assert!(!session.map().contains(id));
    assert!(!session.step_open());
    assert_eq!(session.undo_len(), 0);
}

#[test]
fn other_commands_come_back_unchanged() {
    let mut session = session();
    session.new_object_mut(DraftKind::Landmass).fill = Some(Color::BLACK);
    let command = Command::Delete {
        ids: vec![Id::new()],
    };
    assert_eq!(
        session.with_new_object_settings(command.clone()),
        vec![command]
    );
}
