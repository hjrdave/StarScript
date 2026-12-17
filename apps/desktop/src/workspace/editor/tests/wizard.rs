//! The Landmass Wizard: its preview, and the one Undo step that replaces the land (#1166).

use super::*;
use starscript_core::land::LandForm;
use starscript_session::ReplacedLand;

fn settings(seed: u32) -> WizardSettings {
    WizardSettings {
        form: LandForm::Continent,
        land: 0.3,
        scale: 0.5,
        seed,
        area: None,
    }
}

/// The outlines of the Landmasses on `map`, sorted so two Maps compare.
fn land_of(map: &Map) -> Vec<MultiPolygon> {
    let mut outlines: Vec<MultiPolygon> = ReplacedLand::of(map)
        .landmasses
        .iter()
        .filter_map(|&id| match map.node(id) {
            Some(Node::Object(object)) => object.kind.geometry().cloned(),
            _ => None,
        })
        .collect();
    outlines.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
    outlines
}

#[test]
fn the_preview_changes_with_the_settings_and_leaves_the_map_and_history_alone() {
    let (mut editor, square) = editor_with_square();
    let revision = editor.map().revision();
    let steps = editor.history_steps();

    let summary = editor.preview_wizard(&settings(1));
    assert!(editor.wizard_previewing());
    assert_eq!(summary.replaced, 1);
    assert!(summary.made > 0);
    let first = land_of(editor.wizard_preview_map().unwrap());
    assert_eq!(first.len(), summary.made);
    // The content the Canvas draws is the preview's.
    let _ = editor.scene_content();

    editor.preview_wizard(&settings(2));
    let second = land_of(editor.wizard_preview_map().unwrap());
    assert_ne!(first, second, "a new seed makes other land");
    let mut more = settings(2);
    more.land = 0.6;
    editor.preview_wizard(&more);
    let larger = land_of(editor.wizard_preview_map().unwrap());
    assert_ne!(larger, second, "more land");
    more.scale = 1.0;
    editor.preview_wizard(&more);
    let coarser = land_of(editor.wizard_preview_map().unwrap());
    assert_ne!(coarser, larger, "another Feature size");
    more.form = LandForm::Island;
    editor.preview_wizard(&more);
    let island = land_of(editor.wizard_preview_map().unwrap());
    assert_ne!(island, coarser, "another Type");

    assert_eq!(editor.map().revision(), revision);
    assert_eq!(editor.history_steps(), steps);
    assert!(editor.map().contains(square));

    editor.end_wizard_preview();
    assert!(!editor.wizard_previewing());
    assert_eq!(editor.map().revision(), revision);
    assert_eq!(editor.history_steps(), steps);
}

#[test]
fn applying_is_one_undo_step_with_the_previewed_land() {
    let (mut editor, square) = editor_with_square();
    let before = land_of(editor.map());
    editor.preview_wizard(&settings(5));
    let previewed = land_of(editor.wizard_preview_map().unwrap());

    assert!(editor.apply_wizard(&settings(5)));
    assert_eq!(editor.undo_label(), Some("Generate Landmasses"));
    assert!(!editor.map().contains(square));
    assert_eq!(land_of(editor.map()), previewed);

    // The panel stays open: the preview follows the new Map and replaces its new land.
    let summary = editor.preview_wizard(&settings(5));
    assert_eq!(summary.replaced, previewed.len());

    editor.undo();
    assert_eq!(land_of(editor.map()), before);
    editor.redo();
    assert_eq!(land_of(editor.map()), previewed);
}

#[test]
fn the_preview_follows_an_edit_made_while_it_shows() {
    let (mut editor, _) = editor_with_square();
    editor.preview_wizard(&settings(3));
    editor.undo();
    let summary = editor.preview_wizard(&settings(3));
    assert_eq!(
        summary.replaced, 0,
        "the Landmass the preview replaced was undone"
    );
}

#[test]
fn the_area_is_an_artboard_or_the_canvas() {
    let mut editor = editor();
    let board = editor.new_art_board().unwrap();
    let mut on_board = settings(1);
    on_board.area = Some(board);
    let area = on_board.wizard(editor.map()).area;
    assert_eq!(area, editor.map().board(board).unwrap().canvas.rect());
    assert_eq!(
        settings(1).wizard(editor.map()).area,
        editor.map().canvas().rect()
    );
}

#[test]
fn feature_size_is_named() {
    assert_eq!(WizardSettings::feature_name(0.1), "Small");
    assert_eq!(WizardSettings::feature_name(0.5), "Medium");
    assert_eq!(WizardSettings::feature_name(0.9), "Large");
}

#[test]
fn the_picture_saved_with_the_map_is_of_the_map_not_the_preview() {
    let (mut editor, _) = editor_with_square();
    let plain = format!("{:?}", editor.map_content());
    editor.preview_wizard(&settings(1));
    assert_ne!(format!("{:?}", editor.scene_content()), plain);
    assert_eq!(format!("{:?}", editor.map_content()), plain);
}

#[test]
fn locked_land_says_why_it_cannot_be_replaced_until_it_is_unlocked() {
    let (mut editor, square) = editor_with_square();
    editor.select(vec![square]);
    editor.set_selection_locked(true);
    editor.preview_wizard(&settings(1));
    let why = editor.wizard_blocked().unwrap().to_owned();
    assert!(why.ends_with("is locked"), "{why}");
    assert_eq!(editor.wizard_summary(), None, "no new land shows");
    assert_eq!(
        land_of(editor.wizard_preview_map().unwrap()),
        land_of(editor.map())
    );

    editor.set_selection_locked(false);
    editor.preview_wizard(&settings(1));
    assert_eq!(editor.wizard_blocked(), None);
    assert!(editor.wizard_summary().is_some());
}
