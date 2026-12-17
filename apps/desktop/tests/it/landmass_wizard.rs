//! The Landmass Wizard on the left rail (#1166): its panel previews new land on the Canvas, and
//! its button replaces the Map's land as one Undo step.

use eframe::egui;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use starscript_core::land::LandForm;
use starscript_core::{Canvas, Command, DistanceUnit, Id, MultiPolygon, Node, Polygon, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::menu::Command as MenuCommand;
use starscript_desktop::shell::SidebarSection;
use starscript_session::ReplacedLand;

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_step_dt(0.25)
        .with_size(egui::vec2(1440.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness.state_mut().new_map(Canvas::new(
        2048,
        1536,
        Scale::new(0.25, DistanceUnit::Miles),
    ));
    harness.run();
    harness
}

/// The app with one Landmass on its Map.
fn app_with_land() -> Harness<'static, DesktopApp> {
    let mut harness = app();
    let editor = harness.state_mut().active_editor_mut().unwrap();
    editor
        .run(Command::CreateLandmass {
            id: Id::new(),
            parent: None,
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![
                    [100.0, 100.0],
                    [600.0, 100.0],
                    [600.0, 500.0],
                    [100.0, 500.0],
                ],
                holes: Vec::new(),
            }]),
            fill: None,
        })
        .unwrap();
    harness.run();
    harness
}

fn click_rail(harness: &mut Harness<'_, DesktopApp>) {
    harness
        .get_by_role_and_label(Role::Button, "Landmass Wizard")
        .click();
    harness.run();
}

/// Opens the panel and previews the settings as they are.
fn preview(harness: &mut Harness<'_, DesktopApp>) {
    click_rail(harness);
    click_button(harness, "Preview Land");
}

fn wizard_open(harness: &Harness<'_, DesktopApp>) -> bool {
    let shell = harness.state().shell();
    shell.sidebar_section() == SidebarSection::Wizard && shell.panel_open()
}

/// The Map's revision and the History's steps: what must not change without the button.
fn state(harness: &Harness<'_, DesktopApp>) -> (u64, (Vec<String>, usize)) {
    let editor = harness.state().editor();
    (editor.map().revision(), editor.history_steps())
}

fn click_button(harness: &mut Harness<'_, DesktopApp>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.run();
}

#[test]
fn opening_the_panel_makes_no_land_until_a_setting_changes() {
    let mut harness = app_with_land();
    let before = state(&harness);
    click_rail(&mut harness);
    assert!(wizard_open(&harness));
    assert!(!harness.state().editor().wizard_previewing());
    for label in ["Replace Land", "Discard"] {
        assert!(
            harness
                .query_by_role_and_label(Role::Button, label)
                .is_none(),
            "{label}"
        );
    }

    // The button is right under the settings.
    let area = harness.get_by_role_and_label(Role::ComboBox, "Area").rect();
    let button = harness
        .get_by_role_and_label(Role::Button, "Preview Land")
        .rect();
    assert!(button.top() - area.bottom() < 80.0, "{button:?}");

    harness.get_by_label("Island").click();
    harness.run();
    assert!(harness.state().editor().wizard_previewing());
    harness.get_by_role_and_label(Role::Button, "Replace Land");
    assert_eq!(state(&harness), before);
}

#[test]
fn the_type_is_continent_until_island_is_picked() {
    let mut harness = app_with_land();
    click_rail(&mut harness);
    let form = |harness: &Harness<'_, DesktopApp>| {
        let tab = harness.state().active_tab();
        harness.state().tabs()[tab].wizard_settings().form
    };
    assert_eq!(form(&harness), LandForm::Continent);
    harness.get_by_label("Island").click();
    harness.run();
    assert_eq!(form(&harness), LandForm::Island);
}

#[test]
fn closing_the_panel_drops_the_preview_and_opening_it_again_starts_none() {
    let mut harness = app_with_land();
    let before = state(&harness);
    preview(&mut harness);
    let summary = harness.state().editor().wizard_summary().unwrap();
    assert_eq!(summary.replaced, 1);
    assert!(
        harness
            .query_by_label_contains("Replaces the 1 Landmass")
            .is_some()
    );
    assert!(harness.query_by_label_contains(", replacing 1").is_some());

    click_rail(&mut harness);
    assert!(!wizard_open(&harness));
    assert!(!harness.state().editor().wizard_previewing());
    click_rail(&mut harness);
    assert!(!harness.state().editor().wizard_previewing());
    assert_eq!(state(&harness), before);
}

#[test]
fn the_dice_previews_a_new_seed_and_changes_nothing_on_the_map() {
    let mut harness = app_with_land();
    let before = state(&harness);
    click_rail(&mut harness);
    let tab = harness.state().active_tab();
    let seed = harness.state().tabs()[tab].wizard_settings().seed;
    click_button(&mut harness, "Re-roll");
    assert_ne!(harness.state().tabs()[tab].wizard_settings().seed, seed);
    assert!(harness.state().editor().wizard_previewing());
    assert_eq!(state(&harness), before);
}

#[test]
fn replace_land_is_one_undo_step_and_ends_the_preview_with_the_panel_open() {
    let mut harness = app_with_land();
    let (_, (steps, _)) = state(&harness);
    preview(&mut harness);
    let made = harness.state().editor().wizard_summary().unwrap().made;
    click_button(&mut harness, "Replace Land");
    click_button(&mut harness, "Yes");
    let editor = harness.state().editor();
    assert_eq!(editor.undo_label(), Some("Generate Landmasses"));
    assert_eq!(editor.history_steps().0.len(), steps.len() + 1);
    assert_eq!(ReplacedLand::of(editor.map()).landmasses.len(), made);
    assert!(!editor.wizard_previewing());
    assert!(wizard_open(&harness));
}

#[test]
fn replace_land_asks_first_and_no_esc_or_enter_changes_nothing() {
    let question = "Your map and assets will be overwritten.";
    let mut harness = app_with_land();
    let before = state(&harness);
    preview(&mut harness);
    for key in [None, Some(egui::Key::Escape), Some(egui::Key::Enter)] {
        click_button(&mut harness, "Replace Land");
        harness.get_by_label("Are you sure you want to do this?");
        harness.get_by_label(question);
        assert_eq!(state(&harness), before, "nothing happens until Yes");
        if let Some(key) = key {
            harness.key_press(key);
            harness.run();
        } else {
            click_button(&mut harness, "No");
        }
        assert!(harness.query_by_label(question).is_none());
        assert_eq!(state(&harness), before);
        // Still previewing, so the settings can change some more.
        assert!(harness.state().editor().wizard_previewing());
    }
}

#[test]
fn in_a_narrow_window_yes_still_replaces_the_land() {
    // The panel is then an overlay, which a press outside it closes.
    let mut harness = app_with_land();
    let [width, height] = starscript_desktop::theme::metrics::MIN_WINDOW;
    harness.set_size(egui::vec2(width, height));
    harness.run();
    preview(&mut harness);
    click_button(&mut harness, "Replace Land");
    let yes = harness.get_by_role_and_label(Role::Button, "Yes").rect();
    harness.hover_at(yes.center());
    harness.run();
    harness.drag_at(yes.center());
    harness.run();
    harness.drop_at(yes.center());
    harness.run();
    assert_eq!(
        harness.state().editor().undo_label(),
        Some("Generate Landmasses")
    );
    assert!(wizard_open(&harness));
}

#[test]
fn on_a_map_with_no_land_the_button_adds_land() {
    let mut harness = app();
    preview(&mut harness);
    assert!(harness.query_by_label_contains("Replaces the").is_none());
    // Nothing is overwritten, so it doesn't ask.
    click_button(&mut harness, "Add Land");
    assert_eq!(
        harness.state().editor().undo_label(),
        Some("Generate Landmasses")
    );
}

#[test]
fn discard_drops_the_preview_and_leaves_the_panel_open() {
    let mut harness = app_with_land();
    let before = state(&harness);
    preview(&mut harness);
    click_button(&mut harness, "Discard");
    assert!(wizard_open(&harness));
    assert!(!harness.state().editor().wizard_previewing());
    assert_eq!(state(&harness), before);
}

#[test]
fn switching_rail_section_drops_the_preview() {
    let mut harness = app_with_land();
    let before = state(&harness);
    preview(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, "History (⌘⌥5)")
        .click();
    harness.run();
    assert_eq!(
        harness.state().shell().sidebar_section(),
        SidebarSection::History
    );
    assert!(!harness.state().editor().wizard_previewing());
    assert_eq!(state(&harness), before);
}

#[test]
fn the_map_menu_item_opens_the_panel() {
    let mut harness = app_with_land();
    harness.state_mut().run_command(MenuCommand::LandmassWizard);
    harness.run();
    assert!(wizard_open(&harness));
}

/// The app on Home with the New Map dialog open.
fn app_with_new_map_dialog() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_step_dt(0.25)
        .with_size(egui::vec2(1440.0, 900.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness.state_mut().run_command(MenuCommand::NewMap);
    harness.run();
    harness
}

#[test]
fn a_new_map_with_random_land_opens_with_the_previewed_land_and_an_empty_history() {
    let mut harness = app_with_new_map_dialog();
    // None is the default: no settings for the land, and no count in the caption.
    assert!(harness.query_by_label("Amount").is_none());
    harness.get_by_label("Preview: Parchment");

    harness.get_by_label("Random").click();
    harness.run();
    for row in ["Type", "Amount", "Feature size", "Seed"] {
        assert!(harness.query_all_by_label(row).next().is_some(), "{row}");
    }
    assert!(harness.query_by_label("Area").is_none());
    let caption = harness
        .get_by_label_contains("Preview: Parchment, ")
        .value()
        .unwrap();
    click_button(&mut harness, "Create");

    let editor = harness.state().editor();
    let map = editor.map();
    let made = ReplacedLand::of(map).landmasses.len();
    assert!(made > 0);
    let noun = if made == 1 { "Landmass" } else { "Landmasses" };
    assert_eq!(caption, format!("Preview: Parchment, {made} {noun}"));
    let &[top] = map.children(None) else {
        panic!("one Group at the top: {:?}", map.children(None));
    };
    let Some(Node::Group(group)) = map.node(top) else {
        panic!("a Group");
    };
    assert_eq!(group.name, "Generated land");
    assert_eq!(map.children(Some(top)).len(), made);
    assert_eq!(editor.undo_label(), None);
}

#[test]
fn a_new_map_with_no_land_is_as_before() {
    let mut harness = app_with_new_map_dialog();
    harness.get_by_label("Random").click();
    harness.run();
    harness.get_by_label("None").click();
    harness.run();
    click_button(&mut harness, "Create");
    let editor = harness.state().editor();
    assert!(editor.map().children(None).is_empty());
    assert_eq!(editor.undo_label(), None);
}

#[test]
fn the_new_map_dialogs_dice_picks_other_land() {
    let mut harness = app_with_new_map_dialog();
    harness.get_by_label("Random").click();
    harness.run();
    // The fields' text: only the Seed's is changed by the dice.
    let fields = |harness: &Harness<'_, DesktopApp>| -> Vec<Option<String>> {
        harness
            .query_all_by(|node| node.role() == Role::TextInput)
            .map(|node| node.value())
            .collect()
    };
    let before = fields(&harness);
    click_button(&mut harness, "Re-roll");
    let after = fields(&harness);
    let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert_eq!((after.len(), changed), (before.len(), 1));
}

#[test]
fn with_locked_land_the_panel_says_why_and_offers_no_replacement() {
    let mut harness = app_with_land();
    let before = state(&harness);
    let editor = harness.state_mut().active_editor_mut().unwrap();
    let land = ReplacedLand::of(editor.map()).landmasses;
    editor.select(land);
    editor.set_selection_locked(true);
    harness.run();
    preview(&mut harness);
    assert!(harness.query_by_label_contains("is locked").is_some());
    assert!(harness.query_by_label_contains("Preview:").is_none());
    let button = harness.get_by_role_and_label(Role::Button, "Replace Land");
    assert!(button.accesskit_node().is_disabled());
    assert_eq!(state(&harness).1.0.len(), before.1.0.len() + 1, "the lock");
}

#[test]
fn the_new_map_dialog_keeps_its_buttons_on_screen_in_the_smallest_window() {
    let mut harness = app_with_new_map_dialog();
    let [width, height] = starscript_desktop::theme::metrics::MIN_WINDOW;
    harness.set_size(egui::vec2(width, height));
    harness.run();
    harness.get_by_label("Random").scroll_to_me();
    harness.run();
    harness.get_by_label("Random").click();
    harness.run();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
    for label in ["Create", "Cancel"] {
        let button = harness.get_by_role_and_label(Role::Button, label).rect();
        assert!(screen.contains_rect(button), "{label}: {button:?}");
    }
    let title = harness.get_by_label("New Map").rect();
    assert!(screen.contains_rect(title), "title: {title:?}");
    click_button(&mut harness, "Create");
    assert!(
        !ReplacedLand::of(harness.state().editor().map())
            .landmasses
            .is_empty()
    );
}

#[test]
fn the_new_map_dialog_shrinks_back_when_the_land_is_none_again() {
    let mut harness = app_with_new_map_dialog();
    let gap = |harness: &Harness<'_, DesktopApp>| {
        let memory = harness.get_by_label_contains("in memory").rect();
        let create = harness.get_by_role_and_label(Role::Button, "Create").rect();
        create.top() - memory.bottom()
    };
    let before = gap(&harness);
    harness.get_by_label("Random").click();
    harness.run();
    harness.get_by_label("None").click();
    harness.run();
    assert!((gap(&harness) - before).abs() < 1.0, "{}", gap(&harness));
}
