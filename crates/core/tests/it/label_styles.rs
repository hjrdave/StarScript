#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]
use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Color, Command, DistanceUnit, FontFace, History, Id, Label, LabelStyle, LabelStyles,
    Map, Scale,
};

fn map_with_group() -> (Map, Id) {
    let mut map = Map::new(Canvas::new(
        2000,
        2000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Labels".into(),
    })
    .unwrap();
    (map, group)
}

fn style(name: &str, size: f64) -> LabelStyle {
    LabelStyle {
        size,
        fill: Color::rgb(10, 20, 30),
        ..LabelStyle::new(Id::new(), name)
    }
}

fn place(map: &mut Map, group: Id, label: Label) -> Id {
    let id = Id::new();
    map.execute(&Command::CreateLabel {
        id,
        parent: Some(group),
        index: None,
        label: Box::new(Label {
            text: "Name".into(),
            ..label
        }),
    })
    .unwrap();
    id
}

#[test]
fn restyling_a_thousand_labels_is_one_undo_step() {
    let (mut map, group) = map_with_group();
    let realm = style("Realm", 80.0);
    map.execute(&Command::CreateLabelStyle {
        style: realm.clone(),
    })
    .unwrap();
    let ids: Vec<Id> = (0..1000)
        .map(|i| {
            place(
                &mut map,
                group,
                Label {
                    style: realm.id,
                    position: [i as f64, 0.0],
                    ..Label::default()
                },
            )
        })
        .collect();

    let mut history = History::default();
    let bigger = LabelStyle {
        size: 120.0,
        fill: Color::rgb(200, 0, 0),
        ..realm.clone()
    };
    history
        .execute_step(&mut map, &Command::SetLabelStyle { style: bigger }, vec![])
        .unwrap();
    assert_eq!(history.undo_len(), 1);
    for &id in &ids {
        let label = map.resolved_label(id).unwrap();
        assert_eq!(label.size, 120.0);
        assert_eq!(label.fill, Color::rgb(200, 0, 0));
    }

    history.undo(&mut map).unwrap();
    assert!(
        ids.iter()
            .all(|&id| map.resolved_label(id).unwrap().size == 80.0)
    );
    assert_eq!(history.undo_len(), 0);
}

#[test]
fn an_override_wins_over_its_style() {
    let (mut map, group) = map_with_group();
    let realm = style("Realm", 80.0);
    map.execute(&Command::CreateLabelStyle {
        style: realm.clone(),
    })
    .unwrap();
    let own = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            size: Some(30.0),
            ..Label::default()
        },
    );
    let followed = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            ..Label::default()
        },
    );
    map.execute(&Command::SetLabelStyle {
        style: LabelStyle {
            size: 100.0,
            ..realm
        },
    })
    .unwrap();
    assert_eq!(map.resolved_label(own).unwrap().size, 30.0);
    assert_eq!(map.resolved_label(followed).unwrap().size, 100.0);
}

#[test]
fn deleting_a_style_in_use_changes_nothing_visible_and_undoes_in_one_step() {
    let (mut map, group) = map_with_group();
    let realm = style("Realm", 80.0);
    map.execute(&Command::CreateLabelStyle {
        style: realm.clone(),
    })
    .unwrap();
    let plain = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            ..Label::default()
        },
    );
    let tweaked = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            size: Some(12.0),
            ..Label::default()
        },
    );
    let elsewhere = place(&mut map, group, Label::default());
    let before: Vec<_> = [plain, tweaked, elsewhere]
        .map(|id| map.resolved_label(id).unwrap())
        .into();
    assert_eq!(map.labels_using(realm.id).len(), 2);

    let mut history = History::default();
    history
        .execute_step(
            &mut map,
            &Command::DeleteLabelStyle { id: realm.id },
            vec![],
        )
        .unwrap();
    assert_eq!(history.undo_len(), 1);
    let after: Vec<_> = [plain, tweaked, elsewhere]
        .map(|id| map.resolved_label(id).unwrap())
        .into();
    assert_eq!(before, after);
    assert!(map.label_styles().get(realm.id).is_none());
    assert!(map.labels_using(realm.id).is_empty());

    history.undo(&mut map).unwrap();
    assert!(map.label_styles().get(realm.id).is_some());
    assert_eq!(map.labels_using(realm.id).len(), 2);
}

#[test]
fn deleting_a_style_rewrites_locked_labels_too() {
    let (mut map, group) = map_with_group();
    let realm = style("Realm", 80.0);
    map.execute(&Command::CreateLabelStyle {
        style: realm.clone(),
    })
    .unwrap();
    let id = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            ..Label::default()
        },
    );
    map.execute(&Command::SetLocked { id, locked: true })
        .unwrap();
    map.execute(&Command::DeleteLabelStyle { id: realm.id })
        .unwrap();
    assert_eq!(map.resolved_label(id).unwrap().size, 80.0);
}

#[test]
fn the_default_style_stays_and_names_stay_unique() {
    let (mut map, _) = map_with_group();
    assert!(
        map.execute(&Command::DeleteLabelStyle {
            id: LabelStyle::DEFAULT_ID
        })
        .is_err()
    );
    assert!(
        map.execute(&Command::CreateLabelStyle {
            style: style("Default", 10.0)
        })
        .is_err()
    );
    let city = style("City", 40.0);
    map.execute(&Command::CreateLabelStyle {
        style: city.clone(),
    })
    .unwrap();
    assert!(
        map.execute(&Command::RenameLabelStyle {
            id: city.id,
            name: " Default ".into()
        })
        .is_err()
    );
    map.execute(&Command::RenameLabelStyle {
        id: city.id,
        name: "Town".into(),
    })
    .unwrap();
    assert_eq!(map.label_styles().get(city.id).unwrap().name, "Town");
}

#[test]
fn starter_styles_are_valid_and_survive_a_save() {
    let styles = starscript_core::LabelStyles::starter();
    let names: Vec<_> = styles.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Default", "Realm", "City", "Sea", "Range"]);
    assert!(styles.iter().all(|s| s.problem().is_none()));
    let json = serde_json::to_string(&styles).unwrap();
    let back: starscript_core::LabelStyles = serde_json::from_str(&json).unwrap();
    assert_eq!(back, styles);
}

#[test]
fn a_label_must_name_a_known_style() {
    let (mut map, group) = map_with_group();
    let result = map.execute(&Command::CreateLabel {
        id: Id::new(),
        parent: Some(group),
        index: None,
        label: Box::new(Label {
            text: "Lost".into(),
            style: Id::new(),
            ..Label::default()
        }),
    });
    assert!(result.is_err());
}

#[test]
fn styles_survive_a_save_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("styled.ssmap");
    let (mut map, group) = map_with_group();
    let realm = style("Realm", 80.0);
    map.execute(&Command::CreateLabelStyle {
        style: realm.clone(),
    })
    .unwrap();
    let label = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            ..Label::default()
        },
    );
    let (mut file, _) = MapFile::create(&path, &map, None).unwrap();

    map.execute(&Command::SetLabelStyle {
        style: LabelStyle {
            size: 90.0,
            ..realm.clone()
        },
    })
    .unwrap();
    file.save(&map, None).unwrap();

    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.label_styles(), map.label_styles());
    assert_eq!(reopened.resolved_label(label).unwrap().size, 90.0);
}

#[test]
fn labels_saved_before_styles_open_as_overrides_of_the_default_style() {
    let json = r##"{
        "text": "Old", "position": [5, 6], "align": "left", "rotation": 0,
        "font": {"family": "Almendra", "weight": 400, "italic": true}, "size": 33,
        "letter_spacing": 0.1, "line_height": 1.5, "all_caps": true, "fill": "#102030",
        "opacity": 0.5, "halo": {"width": 2, "color": "#ffffff"}
    }"##;
    let label: Label = serde_json::from_str(json).unwrap();
    assert_eq!(label.style, LabelStyle::DEFAULT_ID);
    let map = Map::new(Canvas::new(10, 10, Scale::new(1.0, DistanceUnit::Miles)));
    let resolved = label.resolve(map.label_styles());
    assert_eq!(resolved.font.family, "Almendra");
    assert_eq!(resolved.size, 33.0);
    assert!(resolved.all_caps);
    assert_eq!(resolved.halo.width, 2.0);
    assert_eq!(resolved.opacity, 0.5);
    assert_eq!(resolved.arch, 0.0);
}

#[test]
fn arch_overrides_its_style_round_trips_and_is_range_checked() {
    let style = LabelStyle {
        arch: -0.25,
        ..LabelStyle::default()
    };
    let styles = LabelStyles::new(vec![style]);
    let mut label = Label::default();
    assert_eq!(label.resolve(&styles).arch, -0.25);
    label.arch = Some(0.5);
    assert_eq!(label.resolve(&styles).arch, 0.5);

    let json = serde_json::to_string(&label).unwrap();
    let back: Label = serde_json::from_str(&json).unwrap();
    assert_eq!(back.arch, Some(0.5));

    let mut edited = label.resolve(&styles);
    edited.arch = 0.5;
    assert_eq!(label.with_resolved(&styles, &edited).arch, Some(0.5));
    edited.arch = 0.75;
    assert_eq!(label.with_resolved(&styles, &edited).arch, Some(0.75));

    label.text = "x".into();
    assert_eq!(label.problem(), None);
    label.arch = Some(1.5);
    assert!(label.problem().is_some());
}

#[test]
fn display_text_is_uppercase_only_with_all_caps() {
    let map = Map::new(Canvas::new(10, 10, Scale::new(1.0, DistanceUnit::Miles)));
    let resolve = |all_caps| {
        Label {
            text: "Port Ævar\nnorth".into(),
            all_caps: Some(all_caps),
            ..Label::default()
        }
        .resolve(map.label_styles())
    };
    assert_eq!(resolve(true).display_text(), "PORT ÆVAR\nNORTH");
    assert_eq!(resolve(false).display_text(), "Port Ævar\nnorth");
    assert_eq!(
        resolve(true).text,
        "Port Ævar\nnorth",
        "the stored text is unchanged"
    );
}

#[test]
fn used_font_families_lists_each_family_once() {
    let (mut map, group) = map_with_group();
    assert!(map.used_font_families().is_empty());
    for family in ["Test Serif", "Test Serif", "Test Sans"] {
        let font = FontFace {
            family: family.into(),
            ..FontFace::default()
        };
        place(
            &mut map,
            group,
            Label {
                font: Some(font),
                ..Label::default()
            },
        );
    }
    let default_family = Label::default().resolve(map.label_styles()).font.family;
    place(&mut map, group, Label::default());
    let used = map.used_font_families();
    assert_eq!(used.len(), 3);
    assert!(used.contains("Test Serif") && used.contains("Test Sans"));
    assert!(used.contains(&default_family));
}

fn own_label(map: &Map, id: Id) -> Label {
    match map.node(id) {
        Some(starscript_core::Node::Object(object)) => match &object.kind {
            starscript_core::ObjectKind::Label(label) => (**label).clone(),
            _ => panic!("not a Label"),
        },
        _ => panic!("not an Object"),
    }
}

#[test]
fn update_style_writes_a_labels_overrides_into_its_style_as_one_undo_step() {
    let (mut map, group) = map_with_group();
    let realm = style("Realm", 80.0);
    map.execute(&Command::CreateLabelStyle {
        style: realm.clone(),
    })
    .unwrap();
    let red = Color::rgb(200, 0, 0);
    let source = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            size: Some(120.0),
            fill: Some(red),
            ..Label::default()
        },
    );
    let follower = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            ..Label::default()
        },
    );
    let own_size = place(
        &mut map,
        group,
        Label {
            style: realm.id,
            size: Some(30.0),
            ..Label::default()
        },
    );
    let before = map.resolved_label(source).unwrap();
    let style_before = map.label_styles().get(realm.id).unwrap().clone();

    let mut history = History::default();
    history
        .execute_step(&mut map, &Command::UpdateLabelStyle { id: source }, vec![])
        .unwrap();
    assert_eq!(history.undo_len(), 1);
    assert_eq!(
        Command::UpdateLabelStyle { id: source }.label(),
        "Update Label style"
    );
    // The style has the Label's values, and the Label no longer overrides them.
    let updated = map.label_styles().get(realm.id).unwrap();
    assert_eq!((updated.size, updated.fill), (120.0, red));
    assert_eq!(updated.name, "Realm");
    assert!(!own_label(&map, source).has_overrides());
    assert_eq!(map.resolved_label(source).unwrap(), before);
    // Others following the style pick it up; an override of their own still wins.
    let followed = map.resolved_label(follower).unwrap();
    assert_eq!((followed.size, followed.fill), (120.0, red));
    let kept = map.resolved_label(own_size).unwrap();
    assert_eq!((kept.size, kept.fill), (30.0, red));

    // Undo puts the style and the Label's overrides back together.
    history.undo(&mut map).unwrap();
    assert_eq!(map.label_styles().get(realm.id).unwrap(), &style_before);
    let label = own_label(&map, source);
    assert_eq!((label.size, label.fill), (Some(120.0), Some(red)));
    assert_eq!(map.resolved_label(follower).unwrap().size, 80.0);
}

#[test]
fn update_style_is_refused_for_a_locked_label_one_with_no_overrides_and_not_a_label() {
    let (mut map, group) = map_with_group();
    let plain = place(&mut map, group, Label::default());
    assert!(matches!(
        map.execute(&Command::UpdateLabelStyle { id: plain }),
        Err(starscript_core::CommandError::NoLabelOverrides(id)) if id == plain
    ));
    let sized = place(
        &mut map,
        group,
        Label {
            size: Some(99.0),
            ..Label::default()
        },
    );
    map.execute(&Command::SetLocked {
        id: sized,
        locked: true,
    })
    .unwrap();
    let styles = map.label_styles().clone();
    assert!(
        map.execute(&Command::UpdateLabelStyle { id: sized })
            .is_err()
    );
    assert_eq!(map.label_styles(), &styles);
    assert!(matches!(
        map.execute(&Command::UpdateLabelStyle { id: group }),
        Err(starscript_core::CommandError::NotALabel(_))
    ));
}
