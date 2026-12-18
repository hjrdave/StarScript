//! Map themes: applying one, making one from a Map, theme files and the built-in themes
//! (issue 1161, ADR 0039).

use starscript_core::asset::{PackLibrary, PackRoots, PackSource, parse_manifest, read_pack};
use starscript_core::file::MapFile;
use starscript_core::{
    AssetRef, Background, Canvas, Color, Command, CommandError, DistanceUnit, FillStyle, History,
    Id, Label, LabelBox, LabelBoxShape, LabelStyle, LabelStyles, Lake, Map, MapDefaults,
    MapTemplate, MapTheme, MultiPolygon, Node, ObjectKind, Path, PathPoint, PathStyle, Polygon,
    River, RiverPoint, Scale, Selection, ShoreKind, ShoreStyle, ThemeError, WaveMarks,
};

fn canvas() -> Canvas {
    Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles))
}

fn square(x: f64) -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[x, 0.0], [x + 100.0, 0.0], [x + 100.0, 100.0], [x, 100.0]],
        holes: vec![],
    }])
}

/// A theme unlike the defaults of a new Map in every setting.
fn night() -> MapTheme {
    let mut theme = MapTheme::from_map("Night", &Map::new(canvas()));
    theme.background = Background {
        water: Color::rgb(0x10, 0x18, 0x30),
        ..Background::default()
    };
    theme.land_fill = Color::rgb(0x30, 0x34, 0x40);
    theme.fill_style = FillStyle::FLAT;
    theme.shore = ShoreStyle::landmass_waves();
    theme.lake_fill = Color::rgb(0x20, 0x28, 0x48);
    theme.lake_shore = ShoreStyle::landmass_gradient();
    theme.river_fill = Color::rgb(0x22, 0x2a, 0x4a);
    theme.path_style = PathStyle::picked("Road").unwrap();
    theme
}

fn apply(theme: &MapTheme, reset_overrides: bool) -> Command {
    Command::ApplyTheme {
        theme: Box::new(theme.clone()),
        reset_overrides,
    }
}

fn step(history: &mut History, map: &mut Map, command: &Command) {
    history
        .execute_step(map, command, Selection::default())
        .unwrap();
}

#[test]
fn applying_a_theme_is_one_undo_step() {
    let mut map = Map::new(canvas());
    let mut history = History::new(usize::MAX);
    history
        .execute_step(
            &mut map,
            &Command::CreateLandmass {
                id: Id::new(),
                parent: None,
                index: None,
                geometry: square(0.0),
                fill: None,
            },
            Selection::default(),
        )
        .unwrap();
    let before = map.view();

    step(&mut history, &mut map, &apply(&night(), false));
    let after = map.view();
    assert_ne!(after, before);
    assert_eq!(history.undo_label(), Some("Apply Theme"));

    history.undo(&mut map).unwrap();
    assert_eq!(map.view(), before);
    history.redo(&mut map).unwrap();
    assert_eq!(map.view(), after);
}

#[test]
fn applying_a_theme_sets_the_map_wide_look_but_keeps_the_sheet() {
    let mut map = Map::new(canvas());
    let mut history = History::new(usize::MAX);
    let mut sheet = Background::default();
    sheet.texture.seed = 42;
    let set_sheet = Command::SetBackground { background: sheet };
    step(&mut history, &mut map, &set_sheet);
    let theme = night();
    step(&mut history, &mut map, &apply(&theme, false));

    assert_eq!(map.canvas().background.water, Color::rgb(0x10, 0x18, 0x30));
    assert_eq!(map.canvas().background.texture.seed, 42);
    let defaults = map.defaults();
    assert_eq!(defaults.land_fill, theme.land_fill);
    assert_eq!(defaults.fill_style, FillStyle::FLAT);
    assert_eq!(defaults.shore_for(ShoreKind::Landmass), &theme.shore);
    assert_eq!(defaults.lake_fill, theme.lake_fill);
    assert_eq!(defaults.lake_shore, theme.lake_shore);
    assert_eq!(defaults.river_fill, theme.river_fill);
    assert_eq!(defaults.path_style, theme.path_style);
}

/// Ids of the Objects [`styled_map`] makes.
struct Styled {
    land: Id,
    own_land: Id,
    lake: Id,
    own_lake: Id,
    river: Id,
    own_river: Id,
    path: Id,
    own_path: Id,
    label: Id,
}

const OWN: Color = Color::rgb(0xaa, 0x11, 0x22);

/// A Map with one Object of each themed kind that follows the defaults, and one with its own
/// settings, plus a Label with its own size and arch.
fn styled_map() -> (Map, Styled) {
    let mut map = Map::new(canvas());
    let ids = Styled {
        land: Id::new(),
        own_land: Id::new(),
        lake: Id::new(),
        own_lake: Id::new(),
        river: Id::new(),
        own_river: Id::new(),
        path: Id::new(),
        own_path: Id::new(),
        label: Id::new(),
    };
    let landmass = |id, x, fill| Command::CreateLandmass {
        id,
        parent: None,
        index: None,
        geometry: square(x),
        fill,
    };
    let lake = |id, x, fill| Command::CreateLake {
        id,
        parent: None,
        index: None,
        geometry: square(x),
        fill,
    };
    let river = |id, fill: Option<Color>| {
        let river = River::new(vec![
            RiverPoint::new([0.0, 300.0], 8.0),
            RiverPoint::new([200.0, 320.0], 8.0),
        ]);
        Command::CreateRiver {
            id,
            parent: None,
            index: None,
            river: Box::new(match fill {
                Some(fill) => river.with_fill(fill),
                None => river,
            }),
        }
    };
    let path = |id, style: PathStyle| Command::CreatePath {
        id,
        parent: None,
        index: None,
        path: Box::new(
            Path::new(vec![
                PathPoint::new([0.0, 500.0]),
                PathPoint::new([300.0, 500.0]),
            ])
            .with_style(style),
        ),
    };
    for command in [
        landmass(ids.land, 0.0, None),
        landmass(ids.own_land, 150.0, Some(OWN)),
        Command::SetFillStyle {
            ids: vec![ids.own_land],
            style: Some(FillStyle::FLAT),
        },
        Command::SetShore {
            ids: vec![ids.own_land],
            shore: Some(ShoreStyle::landmass_gradient()),
        },
        lake(ids.lake, 300.0, None),
        lake(ids.own_lake, 450.0, Some(OWN)),
        river(ids.river, None),
        river(ids.own_river, Some(OWN)),
        path(ids.path, PathStyle::default()),
        path(ids.own_path, PathStyle::picked("Border").unwrap()),
        Command::CreateLabel {
            id: ids.label,
            parent: None,
            index: None,
            label: Box::new(Label {
                text: "Here".into(),
                size: Some(99.0),
                arch: Some(0.5),
                ..Label::default()
            }),
        },
    ] {
        map.execute(&command).unwrap();
    }
    (map, ids)
}

fn kind(map: &Map, id: Id) -> &ObjectKind {
    match map.node(id) {
        Some(Node::Object(object)) => &object.kind,
        _ => panic!("{id} is not an Object"),
    }
}

fn river_fill(map: &Map, id: Id) -> Color {
    match kind(map, id) {
        ObjectKind::River(river) => river.fill(),
        _ => panic!("not a River"),
    }
}

fn path_style(map: &Map, id: Id) -> PathStyle {
    match kind(map, id) {
        ObjectKind::Path(path) => path.style.clone(),
        _ => panic!("not a Path"),
    }
}

fn label(map: &Map, id: Id) -> Label {
    match kind(map, id) {
        ObjectKind::Label(label) => (**label).clone(),
        _ => panic!("not a Label"),
    }
}

#[test]
fn objects_that_follow_the_defaults_change_and_objects_with_their_own_keep_them() {
    let (mut map, ids) = styled_map();
    let theme = night();
    map.execute(&apply(&theme, false)).unwrap();

    assert_eq!(kind(&map, ids.land).fill(), Some(theme.land_fill));
    assert_eq!(map.fill_style(ids.land), FillStyle::FLAT);
    assert_eq!(map.shore(ids.land), Some(&theme.shore));
    assert_eq!(kind(&map, ids.lake).fill(), Some(theme.lake_fill));
    assert_eq!(map.shore(ids.lake), Some(&theme.lake_shore));
    assert_eq!(river_fill(&map, ids.river), theme.river_fill);
    assert_eq!(path_style(&map, ids.path), theme.path_style);

    assert_eq!(kind(&map, ids.own_land).fill(), Some(OWN));
    assert_eq!(
        map.shore(ids.own_land),
        Some(&ShoreStyle::landmass_gradient())
    );
    assert_eq!(kind(&map, ids.own_lake).fill(), Some(OWN));
    assert_eq!(river_fill(&map, ids.own_river), OWN);
    assert_eq!(
        path_style(&map, ids.own_path),
        PathStyle::picked("Border").unwrap()
    );
    assert_eq!(label(&map, ids.label).size, Some(99.0));
}

#[test]
fn resetting_overrides_gives_every_object_the_theme() {
    let (mut map, ids) = styled_map();
    let theme = night();
    map.execute(&apply(&theme, true)).unwrap();

    assert_eq!(kind(&map, ids.own_land).fill(), Some(theme.land_fill));
    assert_eq!(kind(&map, ids.own_land).fill_style(), None);
    assert_eq!(map.shore(ids.own_land), Some(&theme.shore));
    assert_eq!(kind(&map, ids.own_lake).fill(), Some(theme.lake_fill));
    assert_eq!(river_fill(&map, ids.own_river), theme.river_fill);
    assert_eq!(path_style(&map, ids.own_path), theme.path_style);
    let label = label(&map, ids.label);
    assert_eq!(label.size, None);
    // The arch places the text rather than styles it, so it stays.
    assert_eq!(label.arch, Some(0.5));
}

#[test]
fn resetting_overrides_leaves_locked_objects_alone() {
    let (mut map, ids) = styled_map();
    map.execute(&Command::SetLocked {
        id: ids.own_land,
        locked: true,
    })
    .unwrap();
    map.execute(&apply(&night(), true)).unwrap();
    assert_eq!(kind(&map, ids.own_land).fill(), Some(OWN));
}

#[test]
fn theme_label_styles_replace_the_maps_by_id_then_by_name_and_add_the_rest() {
    let mut map = Map::new(canvas());
    let mine = LabelStyle::new(Id::new(), "Realm");
    map.execute(&Command::CreateLabelStyle {
        style: mine.clone(),
    })
    .unwrap();
    let mut theme = night();
    theme.label_styles = LabelStyles::starter();
    map.execute(&apply(&theme, false)).unwrap();

    let names: Vec<&str> = map.label_styles().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Default", "Realm", "City", "Sea", "Range"]);
    let realm = map.label_styles().get(mine.id).unwrap();
    assert_eq!(realm.size, 120.0);
}

#[test]
fn every_artboard_takes_the_theme_background() {
    let mut map = Map::new(canvas());
    let board = Id::new();
    map.execute(&Command::CreateBoard {
        id: board,
        name: None,
        origin: [1000.0, 0.0],
        width: 400,
        height: 300,
        index: None,
    })
    .unwrap();
    map.execute(&apply(&night(), false)).unwrap();
    assert_eq!(
        map.board(board).unwrap().canvas.background.water,
        Color::rgb(0x10, 0x18, 0x30)
    );
}

#[test]
fn an_invalid_theme_is_refused() {
    let mut map = Map::new(canvas());
    let mut theme = night();
    theme.path_style.width = 0.0;
    assert!(matches!(
        map.execute(&apply(&theme, false)),
        Err(CommandError::InvalidTheme(_))
    ));
}

#[test]
fn a_theme_made_from_a_map_gives_a_fresh_map_the_same_look() {
    let source = MapTemplate::starter().unwrap().new_map(canvas());
    let theme = MapTheme::from_map("Parchment copy", &source);
    let mut fresh = Map::new(canvas());
    fresh.execute(&apply(&theme, false)).unwrap();
    assert_eq!(MapTheme::from_map("Parchment copy", &fresh), theme);
    let mut water = source.canvas().background.clone();
    water.texture.seed = fresh.canvas().background.texture.seed;
    assert_eq!(fresh.canvas().background, water);
}

#[test]
fn a_theme_file_round_trips() {
    let theme = MapTheme::from_map(
        "Parchment",
        &MapTemplate::starter().unwrap().new_map(canvas()),
    );
    let text = theme.to_toml().unwrap();
    assert!(text.starts_with("format_version = "), "{text}");
    assert_eq!(MapTheme::parse(&text).unwrap(), theme);
    let mut night = night();
    night.background.waves = Some(WaveMarks::default());
    assert_eq!(MapTheme::parse(&night.to_toml().unwrap()).unwrap(), night);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("parchment.toml");
    theme.save(&path).unwrap();
    assert_eq!(MapTheme::load(&path).unwrap(), theme);
}

#[test]
fn a_theme_file_may_leave_settings_out() {
    let theme = MapTheme::parse(
        "format_version = \"1.0\"\nname = \"Sea\"\n[background]\nwater = \"#102030\"\n",
    )
    .unwrap();
    assert_eq!(theme.name, "Sea");
    assert_eq!(theme.background.water, Color::rgb(0x10, 0x20, 0x30));
    assert_eq!(theme.land_fill, MapTheme::default().land_fill);
}

#[test]
fn a_bad_theme_file_is_an_error() {
    let bad = [
        ("not toml", "this is = = not toml"),
        ("no name", "format_version = \"1.0\""),
        (
            "unknown field",
            "format_version = \"1.0\"\nname = \"A\"\ncolour = 3",
        ),
        ("bad version", "format_version = \"one\"\nname = \"A\""),
        ("newer major", "format_version = \"2.0\"\nname = \"A\""),
        ("empty name", "format_version = \"1.0\"\nname = \" \""),
        (
            "bad color",
            "format_version = \"1.0\"\nname = \"A\"\nland_fill = \"green\"",
        ),
        (
            "out of range",
            "format_version = \"1.0\"\nname = \"A\"\n[path_style]\nwidth = -1.0\ncolor = \"#000000\"",
        ),
    ];
    for (why, text) in bad {
        assert!(MapTheme::parse(text).is_err(), "{why} parsed");
    }
    assert!(matches!(
        MapTheme::parse("format_version = \"2.0\"\nname = \"A\""),
        Err(ThemeError::UnsupportedVersion { .. })
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.toml");
    std::fs::write(&path, "name = 3").unwrap();
    let err = MapTheme::load(&path).unwrap_err();
    assert!(err.to_string().contains("broken.toml"), "{err}");
}

#[test]
fn the_built_in_themes_all_load_and_apply() {
    let (themes, problems) = MapTheme::built_in();
    assert!(problems.is_empty(), "{problems:?}");
    let names: Vec<&str> = themes.iter().map(|theme| theme.name.as_str()).collect();
    assert_eq!(names, ["Atlas", "Night", "Parchment"]);
    for theme in &themes {
        let (mut map, _) = styled_map();
        map.execute(&apply(theme, true)).unwrap();
        assert_eq!(MapTheme::from_map(&theme.name, &map).background, {
            let mut background = theme.background.clone();
            background.texture.seed = map.canvas().background.texture.seed;
            background
        });
    }
}

#[test]
fn the_themed_defaults_survive_save_and_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("themed.ssmap");
    let mut map = Map::new(canvas());
    map.execute(&apply(&night(), false)).unwrap();
    MapFile::create(&path, &map, None).unwrap();
    let (file, opened) = MapFile::open(&path).unwrap();
    assert_eq!(file.format_version().to_string(), "1.42");
    assert_eq!(opened.defaults(), map.defaults());
    assert_eq!(opened.canvas().background, map.canvas().background);
}

#[test]
fn a_map_without_themed_defaults_reads_the_colors_and_style_new_objects_had() {
    let defaults: MapDefaults = serde_json::from_str("{}").unwrap();
    assert_eq!(defaults.river_fill, Lake::DEEP_FILL);
    assert_eq!(defaults.path_style, PathStyle::default());
    let json = serde_json::to_value(MapDefaults::default()).unwrap();
    assert!(json.get("river_fill").is_none() && json.get("path_style").is_none());
}

const PACK: &str = r#"
[pack]
id = "moods"
name = "Moods"
license = "CC0-1.0"
credits = "Nobody."

[[theme]]
id = "dusk"
name = "Dusk"
file = "themes/dusk.toml"
"#;

/// A pack folder in `dir` with `manifest` and, if given, `themes/dusk.toml`.
fn theme_pack(dir: &std::path::Path, manifest: &str, dusk: Option<&str>) -> std::path::PathBuf {
    let pack = dir.join("moods");
    std::fs::create_dir_all(pack.join("themes")).unwrap();
    std::fs::write(pack.join("pack.toml"), manifest).unwrap();
    if let Some(text) = dusk {
        std::fs::write(pack.join("themes/dusk.toml"), text).unwrap();
    }
    pack
}

#[test]
fn an_asset_pack_can_hold_themes_the_library_lists() {
    let dir = tempfile::tempdir().unwrap();
    let mut dusk = night();
    dusk.name = "Dusk".into();
    theme_pack(dir.path(), PACK, Some(&dusk.to_toml().unwrap()));
    let (library, problems) = PackLibrary::load(&PackRoots {
        built_in: dir.path().to_path_buf(),
        user: None,
    });
    assert!(problems.is_empty(), "{problems:?}");
    let listed: Vec<(&str, &str, &str)> = library
        .themes()
        .map(|(pack, theme)| (pack.id.as_str(), theme.id.as_str(), theme.name.as_str()))
        .collect();
    assert_eq!(listed, [("moods", "dusk", "Dusk")]);
    let reference: AssetRef = "moods/dusk".parse().unwrap();
    let (pack, theme) = library.theme(&reference).unwrap();
    assert_eq!(pack.load_theme(theme).unwrap(), dusk);
}

#[test]
fn a_pack_theme_that_is_missing_or_bad_is_a_manifest_error() {
    let dir = tempfile::tempdir().unwrap();
    let pack = theme_pack(dir.path(), PACK, None);
    let errors = read_pack(&pack, PackSource::User).unwrap_err();
    let fields: Vec<_> = errors
        .0
        .iter()
        .map(|e| (e.asset.as_deref(), e.field.as_deref()))
        .collect();
    assert_eq!(fields, [(Some("theme dusk"), Some("file"))]);

    std::fs::write(pack.join("themes/dusk.toml"), "name = 3").unwrap();
    let errors = read_pack(&pack, PackSource::User).unwrap_err().to_string();
    assert!(
        errors.contains("theme dusk") && errors.contains("not valid"),
        "{errors}"
    );

    let no_id = PACK.replace("id = \"dusk\"\n", "");
    let errors = parse_manifest(
        std::path::Path::new("moods/pack.toml"),
        &no_id,
        PackSource::User,
    )
    .unwrap_err()
    .to_string();
    assert!(errors.contains("`id`: is missing"), "{errors}");
}

#[test]
fn a_renamed_starter_style_keeps_its_name_and_no_two_styles_share_one() {
    let mut map = MapTemplate::starter().unwrap().new_map(canvas());
    let realm = map
        .label_styles()
        .iter()
        .find(|s| s.name == "Realm")
        .unwrap()
        .id;
    map.execute(&Command::RenameLabelStyle {
        id: realm,
        name: "Kingdom".into(),
    })
    .unwrap();
    map.execute(&Command::CreateLabelStyle {
        style: LabelStyle::new(Id::new(), "Realm"),
    })
    .unwrap();
    let mut theme = night();
    theme.label_styles = LabelStyles::starter();
    map.execute(&apply(&theme, false)).unwrap();

    let names: Vec<&str> = map.label_styles().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["Default", "Kingdom", "City", "Sea", "Range", "Realm"]
    );
    assert_eq!(map.label_styles().get(realm).unwrap().size, 120.0);
}

#[test]
fn a_theme_file_from_a_newer_minor_format_may_have_fields_this_version_ignores() {
    let newer = "format_version = \"1.999\"\nname = \"A\"\nsparkle = 3";
    assert_eq!(MapTheme::parse(newer).unwrap().name, "A");
}

#[test]
fn the_parchment_theme_is_the_starter_templates_look() {
    let (themes, _) = MapTheme::built_in();
    let parchment = themes.iter().find(|t| t.name == "Parchment").unwrap();
    assert_eq!(
        parchment,
        &MapTheme::from_template(&MapTemplate::starter().unwrap())
    );
}

fn boxed_realm() -> LabelStyles {
    let styles = LabelStyles::starter()
        .iter()
        .map(|style| match style.name.as_str() {
            "Realm" => LabelStyle {
                label_box: LabelBox {
                    shape: LabelBoxShape::Banner,
                    fill: Color::rgb(0x80, 0x20, 0x20),
                    ..LabelBox::default()
                },
                ..style.clone()
            },
            _ => style.clone(),
        })
        .collect();
    LabelStyles::new(styles)
}

#[test]
fn a_themes_label_styles_carry_their_label_box() {
    let mut theme = night();
    theme.label_styles = boxed_realm();
    let realm = theme
        .label_styles
        .iter()
        .find(|s| s.name == "Realm")
        .unwrap()
        .id;

    let parsed = MapTheme::parse(&theme.to_toml().unwrap()).unwrap();
    assert_eq!(parsed, theme);

    let mut map = MapTemplate::starter().unwrap().new_map(canvas());
    map.execute(&apply(&theme, false)).unwrap();
    let applied = &map.label_styles().get(realm).unwrap().label_box;
    assert_eq!(applied.shape, LabelBoxShape::Banner);
    assert_eq!(
        MapTheme::from_map("Night", &map).label_styles,
        theme.label_styles
    );
}

#[test]
fn resetting_overrides_drops_a_labels_own_box() {
    let (mut map, ids) = styled_map();
    let mut own = label(&map, ids.label);
    own.label_box = Some(LabelBox {
        shape: LabelBoxShape::Rectangle,
        ..LabelBox::default()
    });
    map.execute(&Command::SetLabel {
        id: ids.label,
        label: Box::new(own),
    })
    .unwrap();
    map.execute(&apply(&night(), false)).unwrap();
    assert!(label(&map, ids.label).label_box.is_some());
    map.execute(&apply(&night(), true)).unwrap();
    assert_eq!(label(&map, ids.label).label_box, None);
}
