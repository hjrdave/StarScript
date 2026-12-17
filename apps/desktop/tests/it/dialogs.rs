//! The modal dialogs: Esc cancels each, New Map shows its coverage line and sets its size from
//! presets, and Export disables sizes over the cap (no window needed).

use std::path::Path;
use std::time::{Duration, Instant};

use crate::common;
use eframe::egui;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use starscript_core::file::{MapFile, recovery_path};
use starscript_core::{Canvas, DistanceUnit, ExportSettings, Map, Scale, SizeMode};
use starscript_desktop::DesktopApp;
use starscript_desktop::export_dialog::ExportDialog;
use starscript_desktop::export_run;
use starscript_desktop::new_map::NewMapDialog;
use starscript_render::ExportStatus;

fn canvas() -> Canvas {
    Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles))
}

fn app(recovery_dir: &Path) -> Harness<'static, DesktopApp> {
    let recovery_dir = recovery_dir.to_path_buf();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(move |cc| DesktopApp::with_recovery_dir(cc, Some(recovery_dir.clone())));
    harness.run();
    // The app starts on Home with no Map; these tests count tabs from one open Map.
    harness.state_mut().new_map(canvas());
    harness.run();
    harness
}

/// A harness drawing one dialog with the app's theme, which the dialogs' text styles need.
pub(crate) fn dialog_harness<'a, S>(
    mut app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> Harness<'a, S> {
    // The harness draws a frame when built, before the theme can be installed from outside:
    // install it in that frame and draw the dialog from the next.
    let mut installed = false;
    Harness::new_ui_state(
        move |ui, state| {
            if installed {
                app(ui, state);
            } else {
                starscript_desktop::theme::install(ui.ctx());
                installed = true;
            }
        },
        state,
    )
}

fn new_empty_group(harness: &mut Harness<'_, DesktopApp>) {
    common::new_empty_group(harness);
}

#[test]
fn esc_cancels_the_unsaved_changes_question() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("first.ssmap");
    MapFile::create(&file, &Map::new(canvas()), None).unwrap();
    let mut harness = app(dir.path());
    harness.state_mut().open_path(&file);
    harness.run();
    new_empty_group(&mut harness);

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    harness.run();
    harness.get_by_label("Save changes to “first.ssmap”?");
    harness.get_by_label("Don’t Save");

    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Don’t Save").is_none());
    assert_eq!(harness.state().tabs().len(), 2, "the tab stays open");
    assert!(harness.state().tabs()[1].has_unsaved_changes());
}

#[test]
fn esc_closes_the_recovery_question_and_keeps_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("coast.ssmap");
    MapFile::create(&file, &Map::new(canvas()), None).unwrap();
    let mut harness = app(dir.path());
    assert!(harness.state_mut().open_path(&file));
    new_empty_group(&mut harness);
    let started = Instant::now();
    while harness.state().has_unjournaled_changes() {
        harness.step();
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(harness);

    let mut harness = app(dir.path());
    assert!(harness.state_mut().open_path(&file));
    harness.run();
    harness.get_by_label("Recover Changes");
    harness.get_by_label("Discard");

    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Recover Changes").is_none());
    assert!(recovery_path(&file).exists(), "Esc doesn't discard");
}

#[test]
fn esc_cancels_the_new_map_dialog() {
    let mut harness = app(tempfile::tempdir().unwrap().path());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    harness.run();
    harness.get_by_label("Create");

    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Create").is_none());
    assert_eq!(harness.state().tabs().len(), 1);
}

#[test]
fn new_map_shows_the_real_world_coverage() {
    let mut dialog = NewMapDialog::default();
    dialog.open = true;
    let mut harness = dialog_harness(
        |ui, dialog: &mut NewMapDialog| {
            dialog.show(ui.ctx());
        },
        dialog,
    );
    harness.run();
    harness.get_by_label_contains("1,024 × 768 mi");
}

#[test]
fn new_map_presets_and_orientation_set_the_size() {
    let mut dialog = NewMapDialog::default();
    dialog.open = true;
    let mut harness = dialog_harness(
        |ui, dialog: &mut NewMapDialog| {
            dialog.show(ui.ctx());
        },
        dialog,
    );
    harness.run();
    assert_eq!(preset_shown(&harness), "Standard · 4096 × 3072");
    harness.get_by_label_contains("About 48 MB in memory");

    harness.get_by_label("Portrait").click();
    harness.run();
    assert_eq!(harness.state().size(), (3072, 4096));

    assert_eq!(preset_shown(&harness), "Standard · 3072 × 4096");
    harness
        .get_by_role_and_label(Role::ComboBox, "Preset")
        .click();
    harness.run();
    harness.get_by_label("HD · 1920 × 1080").click();
    harness.run();
    // Portrait is kept.
    assert_eq!(harness.state().size(), (1080, 1920));

    harness.get_by_label("Square").click();
    harness.run();
    assert_eq!(harness.state().size(), (1080, 1080));
    assert_eq!(preset_shown(&harness), "Custom");
}

/// What the Preset menu shows as chosen.
fn preset_shown(harness: &Harness<'_, NewMapDialog>) -> String {
    let preset = harness.get_by_role_and_label(Role::ComboBox, "Preset");
    preset
        .value()
        .unwrap_or_else(|| panic!("the Preset menu has no value: {preset:?}"))
}

fn template_dialog() -> Harness<'static, NewMapDialog> {
    let mut dialog = NewMapDialog::default();
    dialog.open = true;
    dialog_harness(
        |ui, dialog: &mut NewMapDialog| {
            dialog.show(ui.ctx());
        },
        dialog,
    )
}

#[test]
fn new_map_offers_every_template_with_the_starter_selected() {
    let mut harness = template_dialog();
    harness.run();
    assert!(harness.state().templates().len() >= 2);
    assert_eq!(harness.state().templates()[0].id(), "starter");
    let starter = harness.state().templates()[0].name().to_owned();
    assert_eq!(harness.state().selected_name(), Some(starter.as_str()));
    for template in harness.state().templates() {
        harness.get_by_label(template.name());
    }
    harness.get_by_label(&format!("Preview: {starter}"));
}

#[test]
fn picking_a_template_card_updates_the_preview_and_the_map() {
    let mut harness = template_dialog();
    harness.run();
    let names: Vec<String> = harness
        .state()
        .templates()
        .iter()
        .map(|t| t.name().to_owned())
        .collect();
    for name in names {
        // Cards past the second row are scrolled out of view until scrolled to.
        harness.get_by_label(&name).scroll_to_me();
        harness.run();
        harness.get_by_label(&name).click();
        harness.run();
        harness.get_by_label(&format!("Preview: {name}"));
        assert_eq!(harness.state().selected_name(), Some(name.as_str()));
        let template = harness.state().chosen_template().unwrap();
        assert_eq!(template.name(), name);
        let (map, _, problem) =
            starscript_desktop::new_map::start_map_from(Ok(template.clone()), canvas());
        assert_eq!(problem, None);
        assert_same_look(&map.canvas().background, template.background());
    }
}

/// A dialog on a user templates folder holding one template called "Moonlit Atlas".
#[allow(
    clippy::unwrap_used,
    reason = "a test helper; a failure fails the test"
)]
fn user_template_dialog(user: &Path) -> Harness<'static, NewMapDialog> {
    let parchment = starscript_core::MapTemplate::load_all()
        .0
        .into_iter()
        .find(|t| t.id() == "starter")
        .unwrap();
    let map = parchment.new_map(canvas());
    starscript_core::MapTemplate::from_map("Moonlit Atlas", &map, parchment.default_groups())
        .save_to(user)
        .unwrap();
    let mut dialog = NewMapDialog::with_user_dir(Some(user.to_path_buf()));
    dialog.open = true;
    dialog_harness(
        |ui, dialog: &mut NewMapDialog| {
            dialog.show(ui.ctx());
        },
        dialog,
    )
}

#[test]
fn new_map_lists_a_user_template_beside_the_built_in_ones() {
    let user = tempfile::tempdir().unwrap();
    let mut harness = user_template_dialog(user.path());
    harness.run();
    assert!(harness.state().problems().is_empty());
    harness.get_by_label("Parchment");
    harness.get_by_label("Moonlit Atlas").scroll_to_me();
    harness.run();
    harness.get_by_label("Moonlit Atlas").click();
    harness.run();
    harness.get_by_label("Preview: Moonlit Atlas");

    let template = harness.state().chosen_template().unwrap();
    assert!(!template.is_built_in());
    let (map, _, problem) = starscript_desktop::new_map::start_map_from(Ok(template), canvas());
    assert_eq!(problem, None);
    let parchment = starscript_core::MapTemplate::load_all().0;
    let parchment = parchment.iter().find(|t| t.id() == "starter").unwrap();
    assert_same_look(&map.canvas().background, parchment.background());
    assert_eq!(map.defaults(), parchment.defaults());
}

#[test]
fn a_broken_user_template_shows_a_message_and_the_rest_still_load() {
    let user = tempfile::tempdir().unwrap();
    std::fs::write(user.path().join("broken.json"), "{}").unwrap();
    let mut harness = user_template_dialog(user.path());
    harness.run();
    assert_eq!(harness.state().problems().len(), 1);
    let message = harness.state().problems()[0].clone();
    harness.get_by_label(&message);
    harness.get_by_label("Moonlit Atlas");
    harness.get_by_label("Parchment");
}

#[test]
fn a_user_template_is_deleted_after_confirming_and_built_in_ones_have_no_delete() {
    fn trash(path: &Path) -> Result<(), starscript_core::asset::TrashError> {
        std::fs::remove_file(path).map_err(Into::into)
    }
    let user = tempfile::tempdir().unwrap();
    let mut harness = user_template_dialog(user.path());
    harness.state_mut().set_trash(trash);
    harness.run();
    assert!(harness.query_by_label("Delete…").is_none());

    harness.get_by_label("Moonlit Atlas").scroll_to_me();
    harness.run();
    harness.get_by_label("Moonlit Atlas").click();
    harness.run();
    harness.get_by_label("Delete…").click();
    harness.run();
    assert!(harness.state().delete_prompt_open());
    // The New Map dialog's own Cancel is under the confirmation's.
    harness.get_all_by_label("Cancel").last().unwrap().click();
    harness.run();
    assert!(user.path().join("moonlit-atlas.json").exists());

    harness.get_by_label("Delete…").click();
    harness.run();
    harness.get_all_by_label("Delete").last().unwrap().click();
    harness.run();
    assert!(!user.path().join("moonlit-atlas.json").exists());
    assert!(harness.query_by_label("Moonlit Atlas").is_none());
    assert!(harness.state().problems().is_empty());
}

#[test]
fn creating_from_each_template_opens_a_map_with_its_background() {
    let dir = tempfile::tempdir().unwrap();
    let mut harness = app(dir.path());
    let (templates, problems) = starscript_core::MapTemplate::load_all();
    assert!(problems.is_empty());
    for template in templates {
        let before = harness.state().tabs().len();
        harness
            .state_mut()
            .new_map_from(Ok(template.clone()), canvas());
        harness.run();
        assert_eq!(harness.state().tabs().len(), before + 1);
        let tab = harness.state().tabs().last().unwrap();
        assert_same_look(
            &tab.editor().map().canvas().background,
            template.background(),
        );
    }
}

#[test]
fn esc_cancels_the_export_dialog() {
    let mut dialog = ExportDialog::default();
    dialog.open_with(&ExportSettings::default(), None);
    let mut harness = dialog_harness(
        |ui, dialog: &mut ExportDialog| {
            dialog.show(ui.ctx(), &canvas());
        },
        dialog,
    );
    harness.run();
    harness.get_by_label("Export");

    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!harness.state().open);
    assert!(harness.query_by_label("Export").is_none());
}

#[test]
fn draw_region_on_canvas_hands_the_settings_to_the_region_tool() {
    use starscript_core::{ExportRegion, Rect};
    use starscript_desktop::export_dialog::DialogAction;

    let settings = ExportSettings {
        region: ExportRegion::Custom {
            rect: Rect {
                min: [10.0, 10.0],
                max: [60.0, 60.0],
            },
        },
        ..ExportSettings::default()
    };
    let mut dialog = ExportDialog::default();
    dialog.open_with(&settings, None);
    let mut harness = dialog_harness(
        |ui, (dialog, action): &mut (ExportDialog, Option<DialogAction>)| {
            if let Some(chosen) = dialog.show(ui.ctx(), &canvas()) {
                *action = Some(chosen);
            }
        },
        (dialog, None),
    );
    harness.run();
    harness.get_by_label("Draw region on Canvas").click();
    harness.run();
    assert_eq!(harness.state().1, Some(DialogAction::DrawRegion(settings)));
}

#[test]
fn export_disables_scale_options_over_the_cap() {
    let wide = Canvas::new(16384, 12288, Scale::new(1.0, DistanceUnit::Miles));
    let mut dialog = ExportDialog::default();
    dialog.open_with(&ExportSettings::default(), None);
    let mut harness = dialog_harness(
        move |ui, dialog: &mut ExportDialog| {
            dialog.show(ui.ctx(), &wide);
        },
        dialog,
    );
    harness.run();
    // 2× is 32,768 px, the cap; 4× and 8× are over it.
    for over in ["4×", "8×"] {
        harness.get_by_label(over).click();
        harness.run();
        assert_eq!(
            harness.state().draft().size,
            SizeMode::Scale { factor: 1.0 }
        );
    }
    harness.get_by_label("2×").click();
    harness.run();
    assert_eq!(
        harness.state().draft().size,
        SizeMode::Scale { factor: 2.0 }
    );
}

type PasteAnswer = Option<starscript_desktop::paste_dialog::Choice>;

fn paste_prompt(gaps: starscript_core::PasteGaps) -> Harness<'static, PasteAnswer> {
    dialog_harness(
        move |ui, answer: &mut PasteAnswer| {
            if answer.is_none() {
                *answer = starscript_desktop::paste_dialog::show(ui.ctx(), &gaps);
            }
        },
        None,
    )
}

#[test]
fn the_paste_popup_lists_each_kind_of_missing_item() {
    let mut harness = paste_prompt(starscript_core::PasteGaps {
        assets: vec!["pack/tree".parse().unwrap()],
        fonts: vec!["Papyrus".into()],
        label_styles: 2,
    });
    harness.run();
    harness.get_by_label("• Assets become placeholders until installed: pack/tree");
    harness.get_by_label("• Fonts are swapped for Noto Serif: Papyrus");
    harness.get_by_label("• 2 labels will follow this Map’s default style");
}

#[test]
fn the_paste_popup_only_lists_what_is_missing() {
    let mut harness = paste_prompt(starscript_core::PasteGaps {
        label_styles: 1,
        ..Default::default()
    });
    harness.run();
    harness.get_by_label("• 1 label will follow this Map’s default style");
    assert!(harness.query_by_label_contains("Assets become").is_none());
    assert!(harness.query_by_label_contains("Fonts are").is_none());
}

#[test]
fn the_paste_popup_pastes_on_confirm_and_not_on_cancel() {
    let gaps = starscript_core::PasteGaps {
        label_styles: 1,
        ..Default::default()
    };
    let mut harness = paste_prompt(gaps.clone());
    harness.run();
    harness.get_by_label("Paste anyway").click();
    harness.run();
    assert_eq!(
        *harness.state(),
        Some(starscript_desktop::paste_dialog::Choice::Paste)
    );

    let mut harness = paste_prompt(gaps.clone());
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    assert_eq!(
        *harness.state(),
        Some(starscript_desktop::paste_dialog::Choice::Cancel)
    );

    let mut harness = paste_prompt(gaps);
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        *harness.state(),
        Some(starscript_desktop::paste_dialog::Choice::Cancel)
    );
}

#[test]
fn esc_cancels_the_export_progress_dialog() {
    let mut harness = dialog_harness(
        |ui, canceled: &mut bool| {
            if export_run::show_progress(
                ui.ctx(),
                Path::new("/maps/world.png"),
                ExportStatus::Rendering { done: 3, total: 12 },
                Some(Duration::from_secs(20)),
            ) {
                *canceled = true;
            }
        },
        false,
    );
    harness.run();
    harness.get_by_label("3 of 12 tiles");
    harness.get_by_label("20 s left");
    assert!(!harness.state());

    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(*harness.state());
}

#[test]
fn export_progress_shows_the_waiting_state() {
    let mut harness = dialog_harness(
        |ui, _: &mut ()| {
            export_run::show_progress(
                ui.ctx(),
                Path::new("/maps/world.png"),
                ExportStatus::WaitingForDerivedData,
                None,
            );
        },
        (),
    );
    // The spinner repaints for ever, so `run` would never settle.
    harness.step();
    harness.get_by_label("Waiting for rebuild");
}

#[test]
fn use_these_settings_next_time_takes_effect_only_on_create() {
    let mut harness = template_dialog();
    harness.set_size(egui::vec2(1280.0, 800.0));
    harness.run();
    harness.get_by_label("Use these settings next time").click();
    harness.run();
    assert!(harness.state().remember());
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(!harness.state().remember(), "Cancel leaves it as it was");

    harness.state_mut().open = true;
    harness.run();
    harness.get_by_label("Use these settings next time").click();
    harness.run();
    harness.get_by_label("Create").click();
    harness.run();
    assert!(!harness.state().open);
    assert!(harness.state().remember(), "the box stays on after Create");
}

/// A new Map has the template's background on a sheet of its own: the same in all but a
/// fresh, non-zero seed.
fn assert_same_look(
    background: &starscript_core::Background,
    template: &starscript_core::Background,
) {
    assert_ne!(background.texture.seed, 0);
    let mut look = template.clone();
    look.texture.seed = background.texture.seed;
    assert_eq!(*background, look);
}
