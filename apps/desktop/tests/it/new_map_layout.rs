//! The New Map dialog's two columns (#1174): the preview on the left, the templates and every
//! setting on the right, all on screen with the buttons and nothing but the template cards
//! scrolling.

use std::path::Path;

use eframe::egui;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::{Canvas, DistanceUnit, MapTemplate, Scale};
use starscript_desktop::new_map::NewMapDialog;
use starscript_desktop::theme;

use crate::dialogs::dialog_harness;

/// The window StarScript opens with, and the smallest it can be.
const WINDOWS: [[f32; 2]; 2] = [[1280.0, 800.0], theme::metrics::MIN_WINDOW];

/// The open dialog, in a window of `size`, with the user templates in `user`.
fn dialog(user: Option<&Path>, size: [f32; 2]) -> Harness<'static, NewMapDialog> {
    let mut dialog = NewMapDialog::with_user_dir(user.map(Path::to_path_buf));
    dialog.open = true;
    let mut harness = dialog_harness(
        |ui, dialog: &mut NewMapDialog| {
            dialog.show(ui.ctx());
        },
        dialog,
    );
    harness.set_size(size.into());
    harness.run();
    harness
}

/// A folder of `count` user templates, "Atlas 1" and up.
fn user_templates(count: usize) -> tempfile::TempDir {
    let names: Vec<String> = (1..=count).map(|i| format!("Atlas {i}")).collect();
    named_templates(&names)
}

/// A folder of user templates called `names`.
#[allow(
    clippy::unwrap_used,
    reason = "a test helper; a failure fails the test"
)]
fn named_templates(names: &[String]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let starter = MapTemplate::starter().unwrap();
    let canvas = Canvas::new(1000, 800, Scale::new(1.0, DistanceUnit::Miles));
    let map = starter.new_map(canvas);
    for name in names {
        MapTemplate::from_map(name, &map, starter.default_groups())
            .save_to(dir.path())
            .unwrap();
    }
    dir
}

fn click(harness: &mut Harness<'_, NewMapDialog>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn button(harness: &Harness<'_, NewMapDialog>, label: &str) -> egui::Rect {
    harness.get_by_role_and_label(Role::Button, label).rect()
}

/// From the title's top to the bottom of Create.
fn height(harness: &Harness<'_, NewMapDialog>) -> f32 {
    button(harness, "Create").bottom() - harness.get_by_label("New Map").rect().top()
}

/// Every row of settings, with Random land, is on screen between the title and the buttons,
/// in order and not overlapping.
fn assert_all_settings_show(harness: &Harness<'_, NewMapDialog>, size: [f32; 2]) {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
    let title = harness.get_by_label("New Map").rect();
    assert!(screen.contains_rect(title), "{size:?}: title {title:?}");
    let mut above = title.bottom();
    for label in [
        "Landscape",
        "One pixel is",
        "Random",
        "Continent",
        "Re-roll",
    ] {
        let rect = harness.get_all_by_label(label).last().map(|n| n.rect());
        let rect = rect.unwrap_or(egui::Rect::NOTHING);
        assert!(rect.top() >= above, "{size:?}: {label} {rect:?} {above}");
        above = rect.bottom();
    }
    for label in ["Create", "Cancel"] {
        let rect = button(harness, label);
        assert!(screen.contains_rect(rect), "{size:?}: {label} {rect:?}");
        assert!(rect.top() >= above, "{size:?}: {label} {rect:?} {above}");
    }
}

#[test]
fn every_setting_and_button_shows_with_random_land_and_many_templates() {
    let user = user_templates(8);
    for size in WINDOWS {
        let mut harness = dialog(Some(user.path()), size);
        click(&mut harness, "Random");
        assert_all_settings_show(&harness, size);
    }
}

#[test]
fn the_dialog_keeps_its_size_whatever_the_land_and_however_many_templates() {
    let user = user_templates(8);
    for size in WINDOWS {
        let mut few = dialog(None, size);
        let before = height(&few);
        click(&mut few, "Random");
        assert!(
            (height(&few) - before).abs() < 0.5,
            "{} {before}",
            height(&few)
        );
        let many = dialog(Some(user.path()), size);
        assert!(
            (height(&many) - before).abs() < 0.5,
            "{} {before}",
            height(&many)
        );
    }
}

#[test]
fn the_preview_is_left_of_the_settings_with_its_captions_under_it() {
    let harness = dialog(None, WINDOWS[0]);
    let caption = harness.get_by_label("Preview: Parchment").rect();
    let coverage = harness
        .get_by_label("1,024 × 768 mi · About 48 MB in memory")
        .rect();
    assert!(coverage.top() >= caption.bottom());
    let card = harness.get_by_label("Parchment").rect();
    assert!(card.left() - caption.left() > 500.0, "{card:?} {caption:?}");
    assert!(caption.top() - card.top() > 400.0, "{card:?} {caption:?}");
}

#[test]
fn the_settings_follow_the_last_row_of_cards() {
    let harness = dialog(None, WINDOWS[0]);
    assert!(harness.state().templates().len() <= 3, "one row");
    let card = harness.get_by_label("Parchment").rect();
    let preset = harness.get_by_role_and_label(Role::ComboBox, "Preset");
    let gap = preset.rect().top() - card.bottom();
    assert!((gap - 12.0).abs() < 1.0, "{gap}");
}

#[test]
fn a_long_template_name_stays_in_the_previews_column_beside_delete() {
    let name = "The Drowned Kingdoms ".repeat(8).trim().to_owned();
    let user = named_templates(std::slice::from_ref(&name));
    let mut harness = dialog(Some(user.path()), WINDOWS[0]);
    assert!(harness.state_mut().select_named(&name));
    harness.run();
    let delete = button(&harness, "Delete…");
    let preset = harness.get_by_label("Landscape").rect();
    assert!(delete.right() < preset.left() - 100.0, "{delete:?}");
    let caption = harness.get_by_label_contains("Preview: ").rect();
    assert!(caption.right() <= delete.left(), "{caption:?} {delete:?}");
}

#[test]
fn unreadable_templates_are_reported_under_the_cards_with_every_setting_still_on_screen() {
    let user = user_templates(8);
    for i in 0..12 {
        std::fs::write(user.path().join(format!("broken-{i}.json")), "{}").unwrap();
    }
    for size in WINDOWS {
        let mut harness = dialog(Some(user.path()), size);
        assert_eq!(harness.state().problems().len(), 12);
        let problem = harness.state().problems()[0].clone();
        let rect = harness.get_all_by_label(&problem).next().unwrap().rect();
        assert!(rect.top() >= harness.get_by_label("Parchment").rect().bottom());
        assert!(
            rect.bottom()
                <= harness
                    .get_by_role_and_label(Role::ComboBox, "Preset")
                    .rect()
                    .top()
        );
        click(&mut harness, "Random");
        assert_all_settings_show(&harness, size);
    }
}

#[test]
fn a_failed_delete_is_reported_above_the_unreadable_templates() {
    fn refuse(_: &Path) -> Result<(), starscript_core::asset::TrashError> {
        Err(std::io::Error::other("no Trash here").into())
    }
    let user = user_templates(1);
    for i in 0..12 {
        std::fs::write(user.path().join(format!("broken-{i}.json")), "{}").unwrap();
    }
    let mut harness = dialog(Some(user.path()), WINDOWS[1]);
    harness.state_mut().set_trash(refuse);
    assert!(harness.state_mut().select_named("Atlas 1"));
    harness.run();
    let delete = button(&harness, "Delete…");
    assert!(delete.height() >= 24.0, "{delete:?}");
    click(&mut harness, "Delete…");
    click(&mut harness, "Delete");
    let message = harness
        .get_by_label_contains("Couldn’t delete “Atlas 1”")
        .rect();
    let preset = harness.get_by_role_and_label(Role::ComboBox, "Preset");
    assert!(message.bottom() <= preset.rect().top(), "{message:?}");
}

/// The widest sample island painted, in points: the template cards have one each.
fn widest_island(harness: &Harness<'_, NewMapDialog>) -> f32 {
    fn widest(shape: &egui::Shape, fill: egui::Color32) -> f32 {
        match shape {
            egui::Shape::Path(path) if path.fill == fill => path.visual_bounding_rect().width(),
            egui::Shape::Vec(shapes) => shapes.iter().map(|s| widest(s, fill)).fold(0.0, f32::max),
            _ => 0.0,
        }
    }
    let land = harness.state().templates()[0].defaults().land_fill;
    let fill = egui::Color32::from_rgba_unmultiplied(land.r, land.g, land.b, land.a);
    let shapes = &harness.output().shapes;
    shapes
        .iter()
        .map(|clipped| widest(&clipped.shape, fill))
        .fold(0.0, f32::max)
}

#[test]
fn with_no_land_only_the_template_cards_show_the_sample_island() {
    let harness = dialog(None, WINDOWS[0]);
    let widest = widest_island(&harness);
    assert!(widest > 0.0, "the cards have one");
    assert!(widest < 109.0, "the preview has none: {widest}");
}
