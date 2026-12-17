//! Editor tests, one file per topic, with the helpers they share here; each test drives
//! the Editor the way a tool would.

mod active_group;
mod copy_paste;
mod labels_and_credits;
mod land_and_water;
mod node_editing;
mod pins_and_locks;
mod scatter_strokes;
mod selection_and_tools;
mod stamp_names;
mod stamp_tool;
mod undo_and_gestures;
mod wizard;

use super::*;
use starscript_core::{Canvas, DistanceUnit, Scale};

fn editor() -> Editor {
    Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )))
}

fn add_stamp(editor: &mut Editor, group: Id, x: f64, y: f64) -> Id {
    let id = Id::new();
    assert!(
        editor
            .run(Command::CreateStamp {
                id,
                parent: Some(group),
                index: None,
                stamp: Box::new(Stamp::new("pack/asset".parse().unwrap(), [x, y])),
            })
            .is_ok()
    );
    id
}

fn editor_with_square() -> (Editor, Id) {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let id = Id::new();
    editor
        .run(Command::CreateLandmass {
            id,
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![starscript_core::Polygon {
                exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
                holes: Vec::new(),
            }]),
            fill: None,
        })
        .unwrap();
    (editor, id)
}

/// An Editor whose sprites come from the core crate's test pack.
fn editor_with_assets() -> Editor {
    use starscript_core::asset::{PackLibrary, PackRoots};
    let roots = PackRoots {
        built_in: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    let mut editor = editor();
    editor.set_sprites(SpriteStore::new(Arc::new(library)));
    editor
}

fn asset(reference: &str) -> AssetRef {
    reference.parse().unwrap()
}

fn square(min: f64, max: f64) -> MultiPolygon {
    MultiPolygon(vec![starscript_core::Polygon {
        exterior: vec![[min, min], [max, min], [max, max], [min, max]],
        holes: Vec::new(),
    }])
}

/// An Editor with a Landmass over (0,0)-(200,200) holding a Lake over (80,80)-(120,120).
fn editor_with_island() -> (Editor, Id) {
    let mut editor = editor_with_assets();
    let group = editor.new_empty_group().unwrap();
    editor
        .run(Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(0.0, 200.0),
            fill: None,
        })
        .unwrap();
    editor
        .run(Command::CreateLake {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(80.0, 120.0),
            fill: None,
        })
        .unwrap();
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    editor.brush_size = 400.0;
    editor.scatter.density = 40.0;
    editor.scatter.spacing = 0.0;
    (editor, group)
}

/// The name of the Group or Object `id`; empty when it has none.
fn name_of(editor: &Editor, id: Id) -> String {
    match editor.map().node(id) {
        Some(Node::Group(group)) => group.name.clone(),
        Some(Node::Object(object)) => object.name.clone().unwrap_or_default(),
        None => panic!("no node {id:?}"),
    }
}
