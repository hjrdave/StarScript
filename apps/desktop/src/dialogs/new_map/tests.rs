//! The New Map dialog's settings: remembered, refused, and the Map it makes.

use super::*;
use eframe::Storage as _;
use std::collections::HashMap;

#[derive(Default)]
struct MemoryStorage(HashMap<String, String>);

impl eframe::Storage for MemoryStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

/// A dialog that starts from what `storage` remembers.
fn loaded(storage: &MemoryStorage) -> NewMapDialog {
    let mut dialog = NewMapDialog::with_user_dir(None);
    dialog.load_remembered(Some(storage));
    dialog
}

fn settings(dialog: &NewMapDialog) -> (u32, u32, f64, DistanceUnit, Option<&str>) {
    let id = dialog.templates.get(dialog.selected).map(MapTemplate::id);
    (
        dialog.width,
        dialog.height,
        dialog.distance,
        dialog.unit,
        id,
    )
}

/// Create with the box on, after choosing a size, a scale and the Flat Color template.
fn remembered_storage() -> MemoryStorage {
    let mut dialog = NewMapDialog::with_user_dir(None);
    (dialog.width, dialog.height) = (2000, 1500);
    (dialog.distance, dialog.unit) = (3.0, DistanceUnit::Kilometres);
    assert!(dialog.select("flat-color"));
    dialog.remember = true;
    assert_eq!(dialog.create().unwrap().id(), "flat-color");
    let mut storage = MemoryStorage::default();
    dialog.store(&mut storage);
    storage
}

#[test]
fn create_with_the_box_on_remembers_the_settings() {
    let mut dialog = NewMapDialog::with_user_dir(None);
    (dialog.width, dialog.height) = (2000, 1500);
    dialog.remember = true;
    dialog.create().unwrap();
    // The same dialog, opened again in this launch, keeps them and the box stays on.
    assert_eq!((dialog.width, dialog.height), (2000, 1500));
    assert!(dialog.remember);

    let storage = remembered_storage();
    let dialog = loaded(&storage);
    assert_eq!(
        settings(&dialog),
        (
            2000,
            1500,
            3.0,
            DistanceUnit::Kilometres,
            Some("flat-color")
        )
    );
    assert!(dialog.remember);
}

#[test]
fn create_with_the_box_off_forgets_the_settings() {
    let mut storage = remembered_storage();
    let mut dialog = loaded(&storage);
    dialog.remember = false;
    assert_eq!(dialog.create().unwrap().id(), "flat-color");
    let defaults = settings(&NewMapDialog::with_user_dir(None))
        .4
        .map(str::to_owned);
    let defaults = (4096, 3072, 0.25, DistanceUnit::Miles, defaults.as_deref());
    assert_eq!(settings(&dialog), defaults);
    dialog.store(&mut storage);
    assert_eq!(storage.get_string(STORAGE_KEY), None);

    let dialog = loaded(&storage);
    assert_eq!(settings(&dialog), defaults);
    assert!(!dialog.remember);
}

#[test]
fn the_land_row_is_remembered_with_the_box_on_and_back_to_none_with_it_off() {
    let choice = |dialog: &NewMapDialog| dialog.land.remembered();
    let mut dialog = NewMapDialog::with_user_dir(None);
    assert_eq!(choice(&dialog), None, "None is the default");
    let land = RememberedLand {
        island: true,
        amount: 0.4,
        feature_size: 0.9,
    };
    dialog.land = LandChoice::random(land);
    let seed = dialog.land.wizard().unwrap().seed;
    dialog.remember = true;
    dialog.create().unwrap();
    // The next Map gets the same kind of land, not the same land.
    assert_eq!(choice(&dialog), Some(land));
    assert_ne!(dialog.land.wizard().unwrap().seed, seed);

    let mut storage = MemoryStorage::default();
    dialog.store(&mut storage);
    let mut dialog = loaded(&storage);
    assert_eq!(choice(&dialog), Some(land));
    dialog.remember = false;
    dialog.create().unwrap();
    assert_eq!(choice(&dialog), None);
}

#[test]
fn a_remembered_template_that_is_gone_selects_the_first() {
    let mut storage = remembered_storage();
    let json = storage.get_string(STORAGE_KEY).unwrap();
    storage.set_string(STORAGE_KEY, json.replace("flat-color", "gone"));
    let dialog = loaded(&storage);
    assert_eq!(dialog.selected, 0);
    assert_eq!((dialog.width, dialog.height), (2000, 1500));
    assert!(dialog.remember);
}

#[test]
fn remembered_settings_that_make_no_canvas_are_ignored() {
    let mut storage = MemoryStorage::default();
    storage.set_string(
        STORAGE_KEY,
        r#"{"width":10,"height":1500,"distance":1.0,"unit":"miles","template":null}"#.into(),
    );
    let dialog = loaded(&storage);
    assert_eq!((dialog.width, dialog.height), DEFAULT_SIDES);
    assert!(!dialog.remember);
    storage.set_string(STORAGE_KEY, "not json".into());
    assert!(!loaded(&storage).remember);
}

#[test]
fn the_defaults_make_a_canvas() {
    let canvas = NewMapDialog::default().canvas().unwrap();
    assert_eq!((canvas.width, canvas.height), (4096, 3072));
    assert_eq!(canvas.scale, Scale::new(0.25, DistanceUnit::Miles));
}

#[test]
fn the_coverage_line_is_the_real_world_size() {
    assert_eq!(NewMapDialog::default().coverage(), "1,024 × 768 mi");
    assert_eq!(
        coverage_text(1000, 800, 2.0, DistanceUnit::Kilometres),
        "2,000 × 1,600 km"
    );
    assert_eq!(
        coverage_text(300, 256, 0.125, DistanceUnit::Miles),
        "37.5 × 32 mi"
    );
    assert_eq!(
        coverage_text(1000, 800, 0.5, DistanceUnit::Leagues),
        "500 × 400 lea"
    );
}

#[test]
fn every_preset_makes_a_canvas_and_the_default_is_standard() {
    for preset in SIZE_PRESETS {
        assert!(
            preset.width >= preset.height,
            "{} is landscape",
            preset.name
        );
        let mut dialog = NewMapDialog::default();
        dialog.choose_preset(preset);
        assert!(dialog.canvas().is_some(), "{}", preset.name);
    }
    assert_eq!(
        NewMapDialog::default().preset().map(|p| p.name),
        Some("Standard")
    );
}

#[test]
fn a_preset_keeps_portrait_and_a_typed_size_is_custom() {
    let mut dialog = NewMapDialog::default();
    dialog.set_orientation(Orientation::Portrait);
    assert_eq!(dialog.size(), (3072, 4096));
    assert_eq!(dialog.preset().map(|p| p.name), Some("Standard"));
    dialog.choose_preset(SIZE_PRESETS[0]);
    assert_eq!(dialog.size(), (1080, 1920));
    dialog.choose_preset(SIZE_PRESETS[3]);
    assert_eq!(dialog.size(), (4096, 4096));
    dialog.width = 4000;
    assert_eq!(dialog.preset(), None);
}

#[test]
fn orientation_follows_the_sides_and_turns_them() {
    assert_eq!(Orientation::of(4096, 3072), Orientation::Landscape);
    assert_eq!(Orientation::of(3072, 4096), Orientation::Portrait);
    assert_eq!(Orientation::of(512, 512), Orientation::Square);
    assert_eq!(Orientation::Portrait.apply(4096, 3072), (3072, 4096));
    assert_eq!(Orientation::Landscape.apply(3072, 4096), (4096, 3072));
    assert_eq!(Orientation::Landscape.apply(4096, 3072), (4096, 3072));
    assert_eq!(Orientation::Square.apply(4096, 3072), (4096, 4096));
}

#[test]
fn the_memory_line_is_four_bytes_a_pixel() {
    let dialog = NewMapDialog {
        width: 4096,
        height: 2880,
        ..NewMapDialog::default()
    };
    // 4096 × 2880 × 4 bytes is 45 MiB.
    assert_eq!(dialog.memory(), "About 45 MB in memory");
}

#[test]
fn sizes_and_scales_out_of_range_are_refused() {
    let dialog = |width, height, distance| NewMapDialog {
        width,
        height,
        distance,
        ..NewMapDialog::default()
    };
    assert!(dialog(100, 3072, 1.0).canvas().is_none());
    assert!(dialog(4096, 20_000, 1.0).canvas().is_none());
    assert!(dialog(4096, 3072, 0.0).problem().is_some());
    assert!(dialog(4096, 3072, f64::NAN).problem().is_some());
    assert!(dialog(256, 16384, 3.0).canvas().is_some());
}

#[test]
fn a_new_map_has_no_groups_and_the_chosen_canvas() {
    let canvas = Canvas::new(1000, 800, Scale::new(2.0, DistanceUnit::Kilometres));
    let (map, groups, problem) = start_map(canvas.clone());
    assert_eq!(problem, None);
    assert_eq!(groups, starscript_core::DefaultGroups::default());
    let mut expected = Canvas {
        background: MapTemplate::starter().unwrap().background().clone(),
        template: Some("Parchment".to_owned()),
        ..canvas
    };
    // A new Map rolls its own sheet of the background.
    let seed = map.canvas().background.texture.seed;
    assert_ne!(seed, 0);
    expected.background.texture.seed = seed;
    assert_eq!(map.canvas(), &expected);
    assert!(map.children(None).is_empty());
    assert_eq!(map.label_styles().len(), 5);
}
