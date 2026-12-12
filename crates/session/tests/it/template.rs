//! Save as Template through the session API, as a CLI or MCP server would call it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::{
    Canvas, DefaultGroups, DistanceUnit, Map, MapTemplate, Scale, TemplateError,
};
use starscript_session::save_as_template;

fn map() -> Map {
    let canvas = Canvas::new(2000, 1000, Scale::new(5.0, DistanceUnit::Kilometres));
    MapTemplate::starter().unwrap().new_map(canvas)
}

#[test]
fn a_saved_template_is_listed_from_the_user_folder() {
    let map = map();
    let groups = MapTemplate::starter().unwrap().default_groups();
    let dir = tempfile::tempdir().unwrap();
    let saved = save_as_template(&map, groups, " My Parchment ", Some(dir.path())).unwrap();
    assert_eq!(saved.name(), "My Parchment");
    assert_eq!(saved.id(), "my-parchment");
    assert!(!saved.is_built_in());
    assert_eq!(
        saved.path(),
        Some(dir.path().join("my-parchment.json").as_path())
    );

    let (loaded, problems) = MapTemplate::load_dir(dir.path());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name(), "My Parchment");
    assert_eq!(loaded[0].default_groups(), groups);
    assert_eq!(loaded[0].background(), &map.canvas().background);
}

#[test]
fn saving_twice_keeps_both_templates() {
    let map = map();
    let dir = tempfile::tempdir().unwrap();
    let first = save_as_template(&map, DefaultGroups::default(), "Mine", Some(dir.path())).unwrap();
    let second =
        save_as_template(&map, DefaultGroups::default(), "Mine", Some(dir.path())).unwrap();
    assert_eq!(first.id(), "mine");
    assert_eq!(second.id(), "mine-2");
    assert_eq!(MapTemplate::load_dir(dir.path()).0.len(), 2);
}

#[test]
fn without_a_user_folder_nothing_is_saved() {
    let result = save_as_template(&map(), DefaultGroups::default(), "Mine", None);
    assert!(matches!(result, Err(TemplateError::NoUserFolder)));
}
