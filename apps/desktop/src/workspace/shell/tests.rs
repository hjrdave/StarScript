use super::status::grouped;
use super::*;
use starscript_core::{Canvas, DistanceUnit, Scale};

#[test]
fn both_columns_are_288_points_wide() {
    let shell = Shell::default();
    assert_eq!(shell.width(Side::Left), 288.0);
    assert_eq!(shell.width(Side::Right), 288.0);
    assert_eq!(metrics::SIDEBAR_WIDTH, 288.0);
    assert_eq!(metrics::PROPERTIES_PANEL_WIDTH, 288.0);
}

#[test]
fn every_section_has_the_same_width_so_switching_leaves_the_canvas_alone() {
    let mut shell = expanded();
    for window in [1180.0, 1280.0, 1360.0, 2400.0] {
        let widths: Vec<f32> = SidebarSection::ALL
            .into_iter()
            .map(|section| {
                shell.set_sidebar_section(section);
                shell.layout(window).canvas_width(window)
            })
            .collect();
        assert!(
            widths.windows(2).all(|w| w[0] == w[1]),
            "{window}: {widths:?}"
        );
    }
}

#[test]
fn stored_state_survives_a_round_trip_and_has_no_widths() {
    let mut shell = Shell::default();
    shell.set_sidebar_section(SidebarSection::Map);
    shell.layers_collapsed = false;
    let json = serde_json::to_string(&shell).unwrap();
    assert!(!json.contains("width"), "{json}");
    assert_eq!(serde_json::from_str::<Shell>(&json).unwrap(), shell);
}

#[test]
fn state_saved_with_widths_by_an_older_version_still_loads() {
    let json = r#"{
        "sidebar_section": "Map",
        "layers_width": 300.0,
        "map_width": 5000.0,
        "properties_width": 10.0,
        "layers_collapsed": false,
        "show_bounds": true,
        "panels_hidden": false
    }"#;
    let old: Shell = serde_json::from_str(json).unwrap();
    assert_eq!(old.sidebar_section(), SidebarSection::Map);
    assert!(!old.layers_collapsed() && old.show_bounds());
    // The saved widths are ignored.
    assert_eq!(old.width(Side::Left), metrics::SIDEBAR_WIDTH);
    assert_eq!(old.width(Side::Right), metrics::PROPERTIES_PANEL_WIDTH);
}

#[test]
fn the_sidebar_section_defaults_to_layers_and_is_stored() {
    let old: Shell = serde_json::from_str(r#"{"layers_width": 300}"#).unwrap();
    assert_eq!(old.sidebar_section(), SidebarSection::Layers);
    let json = serde_json::to_string(&Shell::default()).unwrap();
    assert!(json.contains("sidebar_section"));
}

#[test]
fn show_bounds_defaults_off_and_is_stored() {
    assert!(!Shell::default().show_bounds());
    let old: Shell = serde_json::from_str(r#"{"layers_width": 300}"#).unwrap();
    assert!(!old.show_bounds());
    let mut shell = Shell::default();
    shell.set_show_bounds(true);
    let json = serde_json::to_string(&shell).unwrap();
    let back: Shell = serde_json::from_str(&json).unwrap();
    assert!(back.show_bounds());
}

fn expanded() -> Shell {
    let mut shell = Shell::default();
    shell.set_layers_collapsed(false);
    shell
}

#[test]
fn the_left_sidebar_starts_collapsed_to_its_rail() {
    let shell = Shell::default();
    assert!(shell.layers_collapsed());
    assert_eq!(shell.layout(1500.0).layers, PanelMode::Rail);
}

#[test]
fn hiding_both_panels_keeps_what_the_user_collapsed() {
    let mut shell = expanded();
    shell.toggle_layers();
    shell.toggle_panels();
    assert!(!shell.layers_shown() && !shell.properties_shown());
    shell.toggle_panels();
    assert!(shell.layers_collapsed());
    assert!(shell.layers_shown() && shell.properties_shown());
}

fn full(width: f32) -> PanelMode {
    PanelMode::Full(width)
}

#[test]
fn at_1360_and_wider_both_panels_show_in_full() {
    let layout = expanded().layout(1360.0);
    assert_eq!(layout.layers, full(288.0));
    assert_eq!(layout.properties, full(288.0));
    assert!(layout.real_world_coordinates);
    assert_eq!(layout.canvas_width(1360.0), 720.0);
    assert_eq!(expanded().layout(2400.0).layers, full(288.0));
}

#[test]
fn from_1180_to_1359_both_panels_keep_their_full_width() {
    for width in [1180.0, 1359.0] {
        let layout = expanded().layout(width);
        assert_eq!(layout.layers, full(288.0));
        assert_eq!(layout.properties, full(288.0));
        assert!(layout.real_world_coordinates);
    }
    // At the narrow end the Canvas still has more than its minimum.
    assert_eq!(expanded().layout(1180.0).canvas_width(1180.0), 540.0);
}

#[test]
fn from_1024_to_1179_layers_is_the_rail_and_the_status_bar_drops_distances() {
    for width in [1100.0, 1179.0] {
        let layout = Shell::default().layout(width);
        assert_eq!(layout.layers, PanelMode::Rail);
        assert_eq!(layout.properties, full(288.0));
        assert!(!layout.real_world_coordinates);
    }
}

#[test]
fn at_the_minimum_both_panels_are_rails() {
    let layout = Shell::default().layout(1024.0);
    assert_eq!(layout.layers, PanelMode::Rail);
    assert_eq!(layout.properties, PanelMode::Rail);
    assert_eq!(
        layout.canvas_width(1024.0),
        1024.0 - 2.0 * metrics::LAYERS_PANEL_RAIL
    );
}

#[test]
fn the_canvas_keeps_480_points() {
    let shell = expanded();
    for width in [640.0, 700.0, 900.0, 1024.0, 1180.0, 1250.0, 1500.0] {
        let layout = shell.layout(width);
        assert!(layout.canvas_width(width) >= CANVAS_MIN_WIDTH, "{width}");
    }
    let layout = Shell::default().layout(700.0);
    assert_eq!(layout.layers, PanelMode::Rail);
}

#[test]
fn a_panel_the_user_collapsed_stays_collapsed_when_the_window_grows() {
    let mut shell = expanded();
    shell.toggle_layers();
    for width in [1024.0, 1250.0, 1400.0, 3000.0] {
        let layout = shell.layout(width);
        assert_eq!(layout.layers, PanelMode::Rail, "{width}");
    }
    // Toggle Properties never collapses it: it stays a full panel wherever there is room.
    shell.toggle_properties();
    assert!(matches!(
        shell.layout(3000.0).properties,
        PanelMode::Full(_)
    ));
    shell.toggle_panels();
    assert_eq!(shell.layout(1500.0).layers, PanelMode::Hidden);
}

#[test]
fn narrowing_the_window_leaves_the_users_state_alone() {
    let shell = expanded();
    let before = shell.clone();
    let _ = shell.layout(1024.0);
    assert_eq!(shell, before);
    // And growing back restores the full layout.
    assert_eq!(shell.layout(1024.0).layers, PanelMode::Rail);
    assert_eq!(shell.layout(1400.0).layers, full(288.0));
}

#[test]
fn the_layers_shortcut_opens_the_overlay_when_the_window_is_too_narrow() {
    let mut shell = expanded();
    shell.set_window_width(1100.0);
    shell.toggle_layers();
    assert!(shell.layers_overlay() && !shell.layers_collapsed());
    shell.toggle_layers();
    assert!(!shell.layers_overlay());
    shell.set_window_width(1400.0);
    shell.toggle_layers();
    assert!(shell.layers_collapsed() && !shell.layers_overlay());
}

#[test]
fn a_shortcut_opens_the_overlay_on_the_first_press_while_the_sidebar_is_collapsed() {
    // The sidebar starts collapsed. In a window too narrow for it, the shortcut opens it over
    // the Canvas at once and leaves the user's collapse alone.
    let mut shell = Shell::default();
    assert!(shell.layers_collapsed());
    shell.set_window_width(1100.0);
    shell.toggle_layers();
    assert!(shell.layers_overlay() && shell.layers_collapsed());
    shell.toggle_layers();
    assert!(!shell.layers_overlay() && shell.layers_collapsed());

    for section in SidebarSection::ALL {
        let mut shell = Shell::default();
        shell.set_window_width(1100.0);
        shell.show_section(section);
        assert!(
            shell.layers_overlay() && shell.layers_collapsed(),
            "{section:?}"
        );
        assert_eq!(shell.sidebar_section(), section);
    }

    // The same for Properties on the right.
    // Properties gives way to a strip below 1100.
    let mut shell = Shell::default();
    shell.set_window_width(1000.0);
    shell.toggle_properties();
    assert!(shell.properties_overlay());
    shell.toggle_properties();
    assert!(!shell.properties_overlay());
}

#[test]
fn in_a_window_with_room_a_shortcut_still_expands_a_collapsed_sidebar() {
    let mut shell = Shell::default();
    shell.set_window_width(1500.0);
    shell.toggle_layers();
    assert!(!shell.layers_collapsed() && !shell.layers_overlay());
    shell.set_layers_collapsed(true);
    shell.show_section(SidebarSection::Boards);
    assert!(!shell.layers_collapsed() && !shell.layers_overlay());
}

#[test]
fn only_one_overlay_is_open_at_a_time() {
    let mut shell = Shell::default();
    shell.set_layers_overlay(true);
    shell.set_properties_overlay(true);
    assert!(shell.properties_overlay() && !shell.layers_overlay());
    shell.close_overlays();
    assert!(!shell.overlay_open());
}

#[test]
fn the_status_bar_gives_real_world_units_for_a_known_scale() {
    let canvas = Canvas::new(4096, 3072, Scale::new(0.25, DistanceUnit::Miles));
    assert_eq!(
        cursor_text(&canvas, [3118.4, 1886.9], true),
        "X 3,118 Y 1,886 px · 779 × 471 mi"
    );
    assert_eq!(
        cursor_text(&canvas, [3118.4, 1886.9], false),
        "X 3,118 Y 1,886 px"
    );
    let canvas = Canvas::new(100, 100, Scale::new(2.0, DistanceUnit::Kilometres));
    assert_eq!(
        cursor_text(&canvas, [-5.0, 12.0], true),
        "X -5 Y 12 px · -10 × 24 km"
    );
}

#[test]
fn grouping_puts_separators_every_three_digits() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1000), "1,000");
    assert_eq!(grouped(-1234567), "-1,234,567");
}

#[test]
fn a_rail_click_opens_a_section_switches_to_another_and_the_open_one_closes() {
    let mut shell = Shell::default();
    shell.set_window_width(1500.0);
    assert!(shell.layers_collapsed() && !shell.panel_open());

    shell.click_layers_rail(SidebarSection::Map);
    assert!(!shell.layers_collapsed() && shell.panel_open());
    assert_eq!(shell.sidebar_section(), SidebarSection::Map);

    // Another icon switches the open panel; the same icon closes it.
    shell.click_layers_rail(SidebarSection::History);
    assert!(shell.panel_open());
    assert_eq!(shell.sidebar_section(), SidebarSection::History);
    shell.click_layers_rail(SidebarSection::History);
    assert!(shell.layers_collapsed() && !shell.panel_open());
    // The section stays, so the next open shows it again.
    assert_eq!(shell.sidebar_section(), SidebarSection::History);
}

#[test]
fn in_a_narrow_window_a_rail_click_opens_over_the_canvas_and_the_same_icon_closes_it() {
    let mut shell = Shell::default();
    shell.set_window_width(1100.0);
    shell.click_layers_rail(SidebarSection::Layers);
    assert!(shell.layers_overlay() && shell.layers_collapsed());
    shell.click_layers_rail(SidebarSection::Map);
    assert!(shell.layers_overlay());
    assert_eq!(shell.sidebar_section(), SidebarSection::Map);
    shell.click_layers_rail(SidebarSection::Map);
    assert!(!shell.layers_overlay());
}

#[test]
fn the_panel_beside_the_rail_pushes_the_canvas_over_by_the_rail_and_the_panel() {
    let closed = Shell::default().layout(1500.0);
    let open = expanded().layout(1500.0);
    let (rail, panel) = (metrics::LAYERS_PANEL_RAIL, metrics::SIDEBAR_WIDTH);
    assert_eq!(
        closed.canvas_width(1500.0) - open.canvas_width(1500.0),
        panel
    );
    assert_eq!(
        1500.0 - open.canvas_width(1500.0) - open.properties.width(),
        rail + panel
    );
}

/// The Wizard is opened on purpose: a launch never starts with its preview over a Map (#1166).
#[test]
fn a_layout_saved_with_the_wizard_open_comes_back_to_layers() {
    let mut shell = Shell::default();
    shell.show_section(SidebarSection::Wizard);
    let json = serde_json::to_string(&shell).unwrap();
    let back = Shell::from_saved(&json).unwrap();
    assert_eq!(back.sidebar_section(), SidebarSection::Layers);
    shell.show_section(SidebarSection::History);
    let json = serde_json::to_string(&shell).unwrap();
    let back = Shell::from_saved(&json).unwrap();
    assert_eq!(back.sidebar_section(), SidebarSection::History);
}
