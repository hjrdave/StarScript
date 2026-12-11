//! The starter template and the default pack flag.

use std::path::Path;

use starscript_core::asset::{PackLibrary, PackSource, parse_manifest};
use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Color, Command, DistanceUnit, FillStyle, Id, Lake, Landmass, MapTemplate, MultiPolygon,
    Node, Scale, ShoreKind, ShoreStyle, TemplateError,
};

fn canvas() -> Canvas {
    Canvas::new(2000, 1000, Scale::new(5.0, DistanceUnit::Kilometres))
}

#[test]
fn the_starter_template_is_a_ready_group_stack() {
    let starter = MapTemplate::starter().unwrap();
    let map = starter.new_map(canvas());
    let expected = Canvas {
        background: starter.background().clone(),
        template: Some("Parchment".to_owned()),
        ..canvas()
    };
    assert_eq!(map.canvas(), &expected);
    map.validate().unwrap();

    let groups: Vec<(String, bool)> = map
        .children(None)
        .iter()
        .map(|&id| match map.node(id) {
            Some(Node::Group(group)) => (group.name.clone(), group.depth_sort),
            _ => panic!("an Object at the top level"),
        })
        .collect();
    assert!(groups.is_empty());
}

#[test]
fn the_starter_template_sets_the_map_wide_defaults() {
    let map = MapTemplate::starter().unwrap().new_map(canvas());
    let defaults = map.defaults();
    assert_eq!(defaults.land_fill, Color::rgb(0xf3, 0xd9, 0xb0));
    assert!(defaults.shore.same_look(&ShoreStyle::inked()));
    assert_eq!(defaults.lake_shore, ShoreStyle::lake_default());
    assert_eq!(defaults.lake_fill, Lake::DEFAULT_FILL);
    assert_eq!(defaults.roughness, Default::default());
    let names: Vec<&str> = map.label_styles().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Default", "Realm", "City", "Sea", "Range"]);
}

#[test]
fn land_painted_into_a_new_map_follows_the_default_land_color() {
    let mut map = MapTemplate::starter().unwrap().new_map(canvas());
    let land = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: land,
        parent: None,
        index: None,
        name: "Layer 001".to_owned(),
    })
    .unwrap();
    let square = starscript_core::Polygon {
        exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        holes: Vec::new(),
    };
    let id = Id::new();
    map.execute(&Command::CreateLandmass {
        id,
        parent: Some(land),
        index: None,
        geometry: MultiPolygon(vec![square]),
        fill: None,
    })
    .unwrap();
    let fill = |map: &starscript_core::Map| match map.node(id) {
        Some(Node::Object(o)) => o.kind.fill(),
        _ => None,
    };
    assert_eq!(fill(&map), Some(map.defaults().land_fill));
    assert_ne!(map.defaults().land_fill, Landmass::DEFAULT_FILL);
}

#[test]
fn templates_with_the_deep_lake_shore_keep_its_deep_lake_fill() {
    // The deep Lake shore is no longer a preset (issue 970), so it reads as a custom look.
    let (templates, problems) = MapTemplate::load_all();
    assert!(problems.is_empty(), "{problems:?}");
    for id in ["flat-color", "still-waters"] {
        let template = templates.iter().find(|t| t.id() == id).unwrap();
        let map = template.new_map(canvas());
        assert_eq!(map.defaults().lake_fill, Lake::DEEP_FILL, "{id}");
        assert_eq!(
            map.defaults().lake_shore.preset_name(ShoreKind::Lake),
            None,
            "{id}"
        );
    }
}

#[test]
fn a_template_can_set_the_land_color() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/templates/starter.json"),
    )
    .unwrap()
    .replace("#f3d9b0", "#102030");
    let map = MapTemplate::parse(&text).unwrap().new_map(canvas());
    assert_eq!(map.defaults().land_fill, Color::rgb(0x10, 0x20, 0x30));
}

#[test]
fn a_map_from_the_template_saves_and_reopens() {
    let map = MapTemplate::starter().unwrap().new_map(canvas());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.view(), map.view());
}

#[test]
fn every_bundled_template_loads_validates_and_round_trips() {
    let (templates, problems) = MapTemplate::load_all();
    assert!(problems.is_empty(), "{problems:?}");
    let ids: Vec<&str> = templates.iter().map(|t| t.id()).collect();
    assert_eq!(ids, ["starter", "flat-color", "still-waters"]);
    let names: Vec<&str> = templates.iter().map(|t| t.name()).collect();
    assert_eq!(names, ["Parchment", "Flat Color", "Still Waters"]);

    let dir = tempfile::tempdir().unwrap();
    let mut backgrounds = Vec::new();
    for template in &templates {
        let map = template.new_map(canvas());
        map.validate().unwrap();
        assert_eq!(map.canvas().width, 2000);
        let path = dir.path().join(format!("{}.ssmap", template.id()));
        MapFile::create(&path, &map, None).unwrap();
        let (_, reopened) = MapFile::open(&path).unwrap();
        assert_eq!(reopened.view(), map.view(), "{}", template.name());
        assert_eq!(reopened.canvas().background, map.canvas().background);
        backgrounds.push(map.canvas().background.clone());
    }
    for (i, background) in backgrounds.iter().enumerate() {
        assert!(!backgrounds[i + 1..].contains(background));
    }
}

#[test]
fn a_map_takes_the_templates_background_and_the_chosen_canvas() {
    let (templates, _) = MapTemplate::load_all();
    let flat = templates.iter().find(|t| t.id() == "flat-color").unwrap();
    let map = flat.new_map(canvas());
    assert_eq!(map.canvas().width, 2000);
    assert_eq!(map.canvas().height, 1000);
    assert_eq!(map.canvas().background.texture.strength, 0.0);
    assert_eq!(map.canvas().background.water, Color::rgb(0x6f, 0x9f, 0xc0));
}

#[test]
fn a_map_remembers_its_template_and_a_background_change_keeps_it() {
    let templates = MapTemplate::load_all().0;
    let parchment = &templates[0];
    let flat = templates.iter().find(|t| t.id() == "flat-color").unwrap();
    let mut map = parchment.new_map(canvas());
    assert_eq!(map.canvas().template.as_deref(), Some("Parchment"));

    let mut history = starscript_core::History::default();
    let original = map.canvas().background.clone();
    let background = flat.background().clone();
    history
        .execute_step(&mut map, &Command::SetBackground { background }, Vec::new())
        .unwrap();
    assert_eq!(map.canvas().background, *flat.background());
    assert_eq!(map.canvas().template.as_deref(), Some("Parchment"));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("changed.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.canvas().background, *flat.background());
    assert_eq!(reopened.canvas().template.as_deref(), Some("Parchment"));

    history.undo(&mut map).unwrap();
    assert_eq!(map.canvas().background, original);
}

#[test]
fn a_background_with_a_texture_strength_out_of_range_is_refused() {
    let mut map = MapTemplate::starter().unwrap().new_map(canvas());
    let mut background = map.canvas().background.clone();
    background.texture.strength = 1.5;
    assert!(map.execute(&Command::SetBackground { background }).is_err());
}

#[test]
fn a_broken_template_is_reported_and_the_rest_still_load() {
    let dir = tempfile::tempdir().unwrap();
    let starter = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/templates/starter.json"),
    )
    .unwrap();
    std::fs::write(dir.path().join("a-broken.json"), "{}").unwrap();
    std::fs::write(dir.path().join("z-fine.json"), &starter).unwrap();
    std::fs::write(dir.path().join("starter.json"), &starter).unwrap();
    std::fs::write(dir.path().join("notes.txt"), "ignored").unwrap();
    let (templates, problems) = MapTemplate::load_dir(dir.path());
    let ids: Vec<&str> = templates.iter().map(|t| t.id()).collect();
    assert_eq!(ids, ["starter", "z-fine"]);
    assert_eq!(problems.len(), 1);
}

#[test]
fn bad_templates_are_refused() {
    let starter = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/templates/starter.json"),
    )
    .unwrap();
    let newer = starter.replace("\"1.31\"", "\"2.0\"");
    assert!(matches!(
        MapTemplate::parse(&newer),
        Err(TemplateError::UnsupportedVersion { .. })
    ));
    let garbled = starter.replace("\"1.31\"", "\"one\"");
    assert!(matches!(
        MapTemplate::parse(&garbled),
        Err(TemplateError::BadVersion(_))
    ));
    assert!(matches!(
        MapTemplate::parse("{}"),
        Err(TemplateError::Parse(_))
    ));
    let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("no-such-template.json");
    assert!(matches!(
        MapTemplate::load(missing),
        Err(TemplateError::Read { .. })
    ));
}

fn pack(extra: &str) -> String {
    format!(
        "[pack]\nid = \"p\"\nname = \"P\"\nlicense = \"CC0-1.0\"\ncredits = \"Nobody.\"\n{extra}"
    )
}

#[test]
fn the_default_pack_is_the_one_flagged() {
    let plain = parse_manifest(Path::new("a/pack.toml"), &pack(""), PackSource::BuiltIn).unwrap();
    assert!(!plain.default);
    let flagged = parse_manifest(
        Path::new("b/pack.toml"),
        &pack("default = true\n").replace("id = \"p\"", "id = \"q\""),
        PackSource::BuiltIn,
    )
    .unwrap();
    assert!(flagged.default);

    let mut library = PackLibrary::default();
    let mut problems = Vec::new();
    library.add(plain, &mut problems);
    assert!(library.default_pack().is_none(), "no pack is flagged yet");
    library.add(flagged, &mut problems);
    assert_eq!(library.default_pack().map(|p| p.id.as_str()), Some("q"));
}

#[test]
fn the_default_flag_must_be_a_boolean() {
    let err = parse_manifest(
        Path::new("a/pack.toml"),
        &pack("default = \"yes\"\n"),
        PackSource::BuiltIn,
    )
    .unwrap_err();
    assert!(err.to_string().contains("pack.default"), "{err}");
}

fn built_in_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/templates")
}

#[test]
fn a_saved_map_reads_back_as_a_template_with_the_same_look() {
    let templates = MapTemplate::load_all().0;
    let parchment = templates.iter().find(|t| t.id() == "starter").unwrap();
    let mut map = parchment.new_map(canvas());
    let land = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: land,
        parent: None,
        index: None,
        name: "Layer 001".to_owned(),
    })
    .unwrap();
    let id = Id::new();
    let square = starscript_core::Polygon {
        exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        holes: Vec::new(),
    };
    map.execute(&Command::CreateLandmass {
        id,
        parent: Some(land),
        index: None,
        geometry: MultiPolygon(vec![square]),
        fill: None,
    })
    .unwrap();

    let groups = parchment.default_groups();
    let saved = MapTemplate::from_map("  My Parchment ", &map, groups);
    let dir = tempfile::tempdir().unwrap();
    let written = saved.save_to(dir.path()).unwrap();
    assert_eq!(written.id(), "my-parchment");
    assert!(!written.is_built_in());

    let (loaded, problems) = MapTemplate::load_dir(dir.path());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name(), "My Parchment");
    assert_eq!(loaded[0].default_groups(), groups);
    // Stored under its name from before ADR 0018, so older templates read the same.
    let json = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect::<String>();
    assert!(json.contains("\"default_layers\""), "{json}");

    let fresh = loaded[0].new_map(canvas());
    fresh.validate().unwrap();
    assert_eq!(fresh.canvas().background, map.canvas().background);
    assert_eq!(fresh.canvas().template.as_deref(), Some("My Parchment"));
    assert_eq!(fresh.defaults(), map.defaults());
    assert_eq!(fresh.children(None), map.children(None));
    assert!(
        fresh.node(id).is_none(),
        "Objects are not part of a template"
    );
}

#[test]
fn saving_never_replaces_a_template_with_the_same_name() {
    let map = MapTemplate::starter().unwrap().new_map(canvas());
    let template = MapTemplate::from_map("Mine", &map, Default::default());
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("templates");
    let first = template.save_to(&folder).unwrap();
    let second = template.save_to(&folder).unwrap();
    assert_eq!((first.id(), second.id()), ("mine", "mine-2"));
}

#[test]
fn user_templates_follow_the_built_in_ones_and_a_broken_one_is_reported() {
    let map = MapTemplate::starter().unwrap().new_map(canvas());
    let user = tempfile::tempdir().unwrap();
    MapTemplate::from_map("Mine", &map, Default::default())
        .save_to(user.path())
        .unwrap();
    std::fs::write(user.path().join("broken.json"), "{}").unwrap();

    let (templates, problems) = MapTemplate::load_all_from(&built_in_dir(), Some(user.path()));
    assert_eq!(problems.len(), 1);
    let names: Vec<&str> = templates.iter().map(|t| t.name()).collect();
    assert_eq!(names.len(), 4);
    assert_eq!(names.last(), Some(&"Mine"));
    assert!(templates[0].is_built_in());
    assert!(!templates[3].is_built_in());

    // A user folder that doesn't exist yet is not a problem.
    let missing = user.path().join("nope");
    let (templates, problems) = MapTemplate::load_all_from(&built_in_dir(), Some(&missing));
    assert_eq!((templates.len(), problems.len()), (3, 0));
}

#[test]
fn user_templates_are_trashed_and_built_in_ones_are_refused() {
    let map = MapTemplate::starter().unwrap().new_map(canvas());
    let user = tempfile::tempdir().unwrap();
    MapTemplate::from_map("Mine", &map, Default::default())
        .save_to(user.path())
        .unwrap();
    let (templates, _) = MapTemplate::load_all_from(&built_in_dir(), Some(user.path()));

    let refused = templates[0].delete(|_| panic!("a built-in template was trashed"));
    assert!(matches!(refused, Err(TemplateError::BuiltIn(_))));

    let mine = templates.last().unwrap();
    let mut trashed = None;
    mine.delete(|path| {
        trashed = Some(path.to_path_buf());
        Ok(())
    })
    .unwrap();
    assert_eq!(trashed, Some(user.path().join("mine.json")));
}

#[test]
fn the_parchment_template_is_the_inked_shore_on_textured_parchment() {
    let inked = MapTemplate::starter().unwrap();
    let defaults = inked.defaults();
    // The coast is the Inked Shore preset, and the panel shows it as picked.
    assert!(defaults.shore.same_look(&ShoreStyle::inked()));
    assert_eq!(
        defaults.shore.preset_name(ShoreKind::Landmass),
        Some("Inked")
    );
    assert_eq!(
        defaults.shore.changed_from_preset(ShoreKind::Landmass),
        None
    );
    // Parchment land, Aged: soft clouds with a fine grain over them.
    assert_eq!(defaults.land_fill, Color::rgb(0xf3, 0xd9, 0xb0));
    assert_eq!(defaults.fill_style, FillStyle::AGED);
    assert_eq!(defaults.fill_style, FillStyle::LANDMASS_DEFAULT);
    assert!(
        defaults
            .fill_style
            .mottle
            .is_some_and(|mottle| mottle.cloudy)
    );
    assert_eq!(defaults.fill_style.problem(), None);
    // A parchment sea, not blue water, with a paper grain and warm, aged edges.
    let water = inked.background().water;
    assert!(water.r > water.b && water.g > water.b);
    let texture = &inked.background().texture;
    assert!(texture.grain > 0.0 && texture.vignette > 0.0 && texture.stains > 0.0);
    assert!(texture.vignette_color.r > texture.vignette_color.b);
    assert_eq!(texture.problem(), None);
}

#[test]
fn the_still_waters_template_is_cloudy_gray_paper_with_wave_marks() {
    use starscript_core::BackgroundStyle;
    let (templates, problems) = MapTemplate::load_all();
    assert!(problems.is_empty(), "{problems:?}");
    let template = templates.iter().find(|t| t.id() == "still-waters").unwrap();
    assert_eq!(template.name(), "Still Waters");
    let background = template.background();
    assert_eq!(background.problem(), None);
    // A cool gray sea: blue at least as strong as red, unlike parchment.
    assert_eq!(background.water, Color::rgb(0xc5, 0xc7, 0xc4));
    let texture = &background.texture;
    assert_eq!(texture.style, BackgroundStyle::Clouds);
    assert_eq!((texture.cloud_detail, texture.cloud_coverage), (0.78, 1.6));
    assert_eq!(
        (texture.vignette_corners, texture.vignette_mottle),
        (0.6, 0.5)
    );
    // Warm, burnt edges, and green wave marks over the water.
    assert!(texture.vignette_color.r > texture.vignette_color.b);
    let waves = background.waves.as_ref().unwrap();
    assert_eq!(waves.color, Color::rgb(0xbd, 0xcf, 0xb5));
    assert!(waves.opacity > 0.0 && waves.spacing[0] > waves.spacing[1]);
    // A new Map keeps the look on its own sheet.
    let map = template.new_map(canvas());
    assert_eq!(map.canvas().background.waves, background.waves);
    assert_eq!(map.canvas().template.as_deref(), Some("Still Waters"));
}

#[test]
fn a_map_with_a_seed_takes_the_templates_look_on_its_own_sheet() {
    let template = MapTemplate::starter().unwrap();
    let map = template.new_map_with_seed(canvas(), 77);
    let background = &map.canvas().background;
    assert_eq!(background.texture.seed, 77);
    let mut look = template.background().clone();
    look.texture.seed = 77;
    assert_eq!(*background, look);
    // Without one, the Map takes the template's own seed.
    let plain = template.new_map(canvas());
    assert_eq!(plain.canvas().background, *template.background());
}
