//! Label boxes: a rectangle, rounded rectangle or banner drawn behind a Label (issue 1160).

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Color, Command, DistanceUnit, History, Id, Label, LabelBox, LabelBoxGeometry,
    LabelBoxShape, LabelStyle, LabelStyles, Map, Point, ResolvedLabel, Scale, TextLine,
};

/// Text 20 wide, from 8 above the position to 2 below it, centered on the position.
fn line() -> TextLine {
    TextLine {
        advances: vec![10.0, 10.0],
        offset: 0.0,
        top: -8.0,
        bottom: 2.0,
    }
}

fn boxed(label_box: LabelBox) -> ResolvedLabel {
    ResolvedLabel {
        label_box,
        ..ResolvedLabel::default()
    }
}

/// Every coordinate rounded to 1e-6, so snapshots don't depend on the last bit of `sin`.
fn rounded(geometry: &LabelBoxGeometry) -> serde_json::Value {
    let round = |ring: &[Point]| -> Vec<[f64; 2]> {
        ring.iter()
            .map(|p| p.map(|v| (v * 1e6).round() / 1e6 + 0.0))
            .collect()
    };
    serde_json::json!({
        "body": round(&geometry.body),
        "ends": geometry.ends.iter().map(|end| serde_json::json!({
            "tail": round(&end.tail),
            "fold": round(&end.fold),
        })).collect::<Vec<_>>(),
        "outline_width": geometry.outline_width,
    })
}

fn banner() -> LabelBox {
    LabelBox {
        shape: LabelBoxShape::Banner,
        padding: 6.0,
        ends: 20.0,
        ..LabelBox::default()
    }
}

#[test]
fn a_label_has_no_box_by_default() {
    let resolved = Label::default().resolve(&LabelStyles::starter());
    assert_eq!(resolved.label_box.shape, LabelBoxShape::None);
}

#[test]
fn a_label_takes_its_style_s_box_and_its_own_wins() {
    let style = LabelStyle {
        label_box: banner(),
        ..LabelStyle::new(Id::new(), "Banner")
    };
    let styles = LabelStyles::new(vec![style.clone()]);
    let label = Label {
        style: style.id,
        ..Label::default()
    };
    assert_eq!(label.resolve(&styles).label_box, banner());

    let own = LabelBox {
        shape: LabelBoxShape::Rounded,
        fill: Color::rgb(0x10, 0x20, 0x30),
        ..LabelBox::default()
    };
    let label = Label {
        label_box: Some(own.clone()),
        ..label
    };
    assert_eq!(label.resolve(&styles).label_box, own);
    assert!(label.has_overrides());

    // A box with no shape hides the style's box.
    let hidden = Label {
        label_box: Some(LabelBox::default()),
        ..label
    };
    assert_eq!(hidden.resolve(&styles).label_box.shape, LabelBoxShape::None);
    let _ = ResolvedLabel::default().label_box;
}

#[test]
fn no_shape_has_no_geometry() {
    assert!(ResolvedLabel::default().box_geometry(&[line()]).is_none());
    let rectangle = LabelBox {
        shape: LabelBoxShape::Rectangle,
        ..LabelBox::default()
    };
    assert!(boxed(rectangle).box_geometry(&[]).is_none());
}

#[test]
fn a_rectangle_is_the_text_box_grown_by_the_padding() {
    let geometry = boxed(LabelBox {
        shape: LabelBoxShape::Rectangle,
        padding: 5.0,
        outline_width: 3.0,
        ..LabelBox::default()
    })
    .box_geometry(&[line()])
    .unwrap();
    assert_eq!(
        geometry.body,
        [[-15.0, -13.0], [15.0, -13.0], [15.0, 7.0], [-15.0, 7.0]]
    );
    assert!(geometry.ends.is_empty());
    assert_eq!(geometry.outline_width, 3.0);
}

#[test]
fn the_box_turns_and_moves_with_the_label() {
    let label = ResolvedLabel {
        position: [100.0, 50.0],
        rotation: 90.0,
        ..boxed(LabelBox {
            shape: LabelBoxShape::Rectangle,
            padding: 0.0,
            ..LabelBox::default()
        })
    };
    let body = label.box_geometry(&[line()]).unwrap().body;
    // (-10, -8) turned a quarter clockwise is (8, -10).
    let [x, y] = body[0];
    assert!(
        (x - 108.0).abs() < 1e-9 && (y - 40.0).abs() < 1e-9,
        "{body:?}"
    );
}

#[test]
fn a_rounded_box_matches_its_snapshot() {
    let geometry = boxed(LabelBox {
        shape: LabelBoxShape::Rounded,
        padding: 5.0,
        corner_radius: 4.0,
        ..LabelBox::default()
    })
    .box_geometry(&[line()])
    .unwrap();
    insta::assert_json_snapshot!(rounded(&geometry));
}

#[test]
fn a_rounded_box_s_radius_is_at_most_half_its_height() {
    let body = boxed(LabelBox {
        shape: LabelBoxShape::Rounded,
        padding: 0.0,
        corner_radius: 100.0,
        ..LabelBox::default()
    })
    .box_geometry(&[line()])
    .unwrap()
    .body;
    let top = body.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let bottom = body.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    let left = body.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    assert!((top + 8.0).abs() < 1e-9 && (bottom - 2.0).abs() < 1e-9);
    assert!((left + 10.0).abs() < 1e-9);
    // Where corners meet, they share one point: the ring has no zero-length edge.
    let ring_edges = body.iter().zip(body.iter().cycle().skip(1));
    for (a, b) in ring_edges {
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9, "{a:?} repeats");
    }
}

#[test]
fn a_banner_matches_its_snapshot() {
    let geometry = boxed(LabelBox {
        shape: LabelBoxShape::Banner,
        padding: 5.0,
        ends: 12.0,
        ..LabelBox::default()
    })
    .box_geometry(&[line()])
    .unwrap();
    assert_eq!(geometry.ends.len(), 2);
    insta::assert_json_snapshot!(rounded(&geometry));
}

#[test]
fn bounds_and_picking_include_the_box() {
    let plain = ResolvedLabel::default().shape(&[line()]);
    assert!(plain.label_box.is_none());
    assert!(!plain.contains([-12.0, 0.0]));

    let shape = boxed(LabelBox {
        shape: LabelBoxShape::Banner,
        padding: 5.0,
        ends: 12.0,
        outline_width: 2.0,
        ..LabelBox::default()
    })
    .shape(&[line()]);
    // The padding, inside the body.
    assert!(shape.contains([-12.0, 0.0]));
    // A banner's tail, past the body's left edge.
    assert!(shape.contains([-20.0, 5.0]));
    // The notch at the tail's outer edge is open.
    assert!(!shape.contains([-26.0, 2.0]));
    let bounds = shape.bounds().unwrap();
    // The tails reach 12 past the body, and half the outline past that.
    assert_eq!(bounds.min, [-28.0, -14.0]);
    assert_eq!(bounds.max, [28.0, 13.0]);
}

/// Runs `command` as one undoable step.
fn step(
    history: &mut History,
    map: &mut Map,
    command: &Command,
) -> Result<(), starscript_core::ExecuteError> {
    history.execute_step(map, command, Vec::new())
}

fn map_with_label() -> (Map, Id, History) {
    let mut map = Map::new(Canvas::new(
        2000,
        2000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let mut history = History::new(usize::MAX);
    let id = Id::new();
    step(
        &mut history,
        &mut map,
        &Command::CreateLabel {
            id,
            parent: None,
            index: None,
            label: Box::new(Label {
                text: "Name".into(),
                ..Label::default()
            }),
        },
    )
    .unwrap();
    (map, id, history)
}

#[test]
fn set_label_box_round_trips_through_undo_and_redo() {
    let (mut map, id, mut history) = map_with_label();
    step(
        &mut history,
        &mut map,
        &Command::SetLabelBox {
            id,
            label_box: Some(banner()),
        },
    )
    .unwrap();
    assert_eq!(history.undo_label(), Some("Change Label Box"));
    assert_eq!(map.resolved_label(id).unwrap().label_box, banner());

    // Clearing the override follows the style again: no box.
    step(
        &mut history,
        &mut map,
        &Command::SetLabelBox {
            id,
            label_box: None,
        },
    )
    .unwrap();
    assert_eq!(
        map.resolved_label(id).unwrap().label_box.shape,
        LabelBoxShape::None
    );

    history.undo(&mut map).unwrap();
    assert_eq!(map.resolved_label(id).unwrap().label_box, banner());
    history.undo(&mut map).unwrap();
    assert_eq!(
        map.resolved_label(id).unwrap().label_box.shape,
        LabelBoxShape::None
    );
    history.redo(&mut map).unwrap();
    assert_eq!(map.resolved_label(id).unwrap().label_box, banner());
}

#[test]
fn a_box_with_bad_settings_is_refused() {
    let (mut map, id, mut history) = map_with_label();
    let bad = LabelBox {
        padding: -1.0,
        ..banner()
    };
    let result = step(
        &mut history,
        &mut map,
        &Command::SetLabelBox {
            id,
            label_box: Some(bad.clone()),
        },
    );
    assert!(result.is_err(), "{result:?}");
    let style = LabelStyle {
        label_box: bad,
        ..map.label_styles().default_style().clone()
    };
    let result = step(&mut history, &mut map, &Command::SetLabelStyle { style });
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn set_label_box_needs_a_label() {
    let (mut map, _, mut history) = map_with_label();
    let result = step(
        &mut history,
        &mut map,
        &Command::SetLabelBox {
            id: Id::new(),
            label_box: Some(banner()),
        },
    );
    assert!(result.is_err(), "{result:?}");
    assert_eq!(history.undo_len(), 1);
}

#[test]
fn editing_a_style_s_box_changes_its_labels_and_undoes() {
    let (mut map, id, mut history) = map_with_label();
    let style = LabelStyle {
        label_box: banner(),
        ..map.label_styles().default_style().clone()
    };
    step(&mut history, &mut map, &Command::SetLabelStyle { style }).unwrap();
    assert_eq!(map.resolved_label(id).unwrap().label_box, banner());
    history.undo(&mut map).unwrap();
    assert_eq!(
        map.resolved_label(id).unwrap().label_box.shape,
        LabelBoxShape::None
    );
}

#[test]
fn boxes_survive_a_save_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("label-boxes.ssmap");
    let (mut map, id, mut history) = map_with_label();
    let style = LabelStyle {
        label_box: LabelBox {
            shape: LabelBoxShape::Rounded,
            corner_radius: 3.5,
            fill_opacity: 0.5,
            ..LabelBox::default()
        },
        ..map.label_styles().default_style().clone()
    };
    step(&mut history, &mut map, &Command::SetLabelStyle { style }).unwrap();
    step(
        &mut history,
        &mut map,
        &Command::SetLabelBox {
            id,
            label_box: Some(banner()),
        },
    )
    .unwrap();
    let (mut file, _) = MapFile::create(&path, &map, None).unwrap();
    file.save(&map, None).unwrap();

    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.label_styles(), map.label_styles());
    assert_eq!(reopened.node(id), map.node(id));
    assert_eq!(reopened.resolved_label(id).unwrap().label_box, banner());
}

#[test]
fn a_style_s_box_moves_with_its_overrides() {
    let (mut map, id, mut history) = map_with_label();
    let realm = LabelStyle::new(Id::new(), "Realm");
    step(
        &mut history,
        &mut map,
        &Command::CreateLabelStyle {
            style: realm.clone(),
        },
    )
    .unwrap();
    let label = Label {
        text: "Name".into(),
        style: realm.id,
        label_box: Some(banner()),
        ..Label::default()
    };
    step(
        &mut history,
        &mut map,
        &Command::SetLabel {
            id,
            label: Box::new(label),
        },
    )
    .unwrap();

    // Update Label style moves the Label's box into its style.
    step(&mut history, &mut map, &Command::UpdateLabelStyle { id }).unwrap();
    assert_eq!(
        map.label_styles().get(realm.id).unwrap().label_box,
        banner()
    );
    assert_eq!(map.resolved_label(id).unwrap().label_box, banner());

    // Deleting the style keeps the box on the Label.
    step(
        &mut history,
        &mut map,
        &Command::DeleteLabelStyle { id: realm.id },
    )
    .unwrap();
    assert_eq!(map.resolved_label(id).unwrap().label_box, banner());
}
