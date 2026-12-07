//! The Canvas's background block: defaults, round-trip and older files.

use starscript_core::{Background, Canvas, Color, DistanceUnit, Scale};

fn canvas() -> Canvas {
    Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles))
}

#[test]
fn a_canvas_without_a_background_block_gets_the_default() {
    let old = r#"{"width":800,"height":600,"scale":{"distance_per_unit":1.0,"unit":"miles"}}"#;
    let parsed: Canvas = serde_json::from_str(old).unwrap();
    assert_eq!(parsed.background, Background::default());
}

#[test]
fn the_default_background_is_left_out_of_the_file() {
    let json = serde_json::to_value(canvas()).unwrap();
    assert!(json.get("background").is_none());
}

#[test]
fn a_custom_background_round_trips() {
    let mut c = canvas();
    c.background.water = Color::rgb(0xe8, 0xd8, 0xb0);
    c.background.texture.strength = 0.0;
    c.background.texture.scale = 2.5;
    c.background.texture.dark = Color::rgb(0x40, 0x30, 0x10);
    let json = serde_json::to_string(&c).unwrap();
    assert!(json.contains("\"background\""));
    let back: Canvas = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}

#[test]
fn a_partial_texture_block_takes_defaults_for_the_rest() {
    let text = r##"{"water":"#112233","texture":{"strength":0.5}}"##;
    let background: Background = serde_json::from_str(text).unwrap();
    assert_eq!(background.water, Color::rgb(0x11, 0x22, 0x33));
    assert_eq!(background.texture.strength, 0.5);
    assert_eq!(background.texture.scale, 1.0);
}

#[test]
fn grain_vignette_and_stains_are_off_and_left_out_unless_set() {
    let texture = Background::default().texture;
    assert_eq!(
        (texture.grain, texture.vignette, texture.stains),
        (0.0, 0.0, 0.0)
    );
    // A texture from before format 1.28 reads with neither.
    let old = r##"{"water":"#112233","texture":{"strength":0.5,"scale":1.0,"light":"#ffffff","dark":"#000000"}}"##;
    let background: Background = serde_json::from_str(old).unwrap();
    assert_eq!(background.texture.grain, 0.0);
    assert_eq!(background.texture.vignette, 0.0);
    assert_eq!(background.texture.stains, 0.0);
    // Switched off, they are not written, so the file reads the same in an older app.
    let mut c = canvas();
    c.background.water = Color::rgb(0xe8, 0xd8, 0xb0);
    let json = serde_json::to_string(&c).unwrap();
    for field in ["grain", "vignette", "stains"] {
        assert!(!json.contains(field), "{field} in {json}");
    }
}

#[test]
fn grain_vignette_and_stains_round_trip() {
    let mut c = canvas();
    let texture = &mut c.background.texture;
    texture.grain = 0.25;
    texture.grain_size = 2.0;
    texture.vignette = 0.6;
    texture.vignette_color = Color::rgb(0xbc, 0x84, 0x48);
    texture.vignette_width = 0.3;
    texture.stains = 0.7;
    assert_eq!(texture.problem(), None);
    let json = serde_json::to_string(&c).unwrap();
    assert!(json.contains("\"vignette_color\":\"#bc8448\""));
    let back: Canvas = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}

#[test]
fn out_of_range_grain_vignette_and_stains_are_problems_and_the_command_refuses_them() {
    use starscript_core::{Command, Map};
    let bad: [fn(&mut starscript_core::BackgroundTexture); 6] = [
        |t| t.grain = 1.5,
        |t| t.grain_size = 0.0,
        |t| t.vignette = -0.1,
        |t| t.vignette_width = f32::NAN,
        |t| t.strength = 2.0,
        |t| t.stains = 1.2,
    ];
    for spoil in bad {
        let mut background = Background::default();
        spoil(&mut background.texture);
        assert!(background.texture.problem().is_some());
        let mut map = Map::new(canvas());
        assert!(map.execute(&Command::SetBackground { background }).is_err());
    }
}

#[test]
fn the_style_is_mottled_and_left_out_unless_set() {
    use starscript_core::BackgroundStyle;
    assert_eq!(
        Background::default().texture.style,
        BackgroundStyle::Mottled
    );
    // A texture from before format 1.29 reads as mottled.
    let old = r##"{"water":"#112233","texture":{"strength":0.5,"grain":0.2}}"##;
    let background: Background = serde_json::from_str(old).unwrap();
    assert_eq!(background.texture.style, BackgroundStyle::Mottled);
    let mut c = canvas();
    c.background.water = Color::rgb(0xe8, 0xd8, 0xb0);
    let json = serde_json::to_string(&c).unwrap();
    assert!(!json.contains("style"), "{json}");
}

#[test]
fn the_paper_style_round_trips() {
    use starscript_core::BackgroundStyle;
    let mut c = canvas();
    c.background.texture.style = BackgroundStyle::Paper;
    let json = serde_json::to_string(&c).unwrap();
    assert!(json.contains("\"style\":\"paper\""), "{json}");
    let back: Canvas = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
    let bad = r##"{"water":"#112233","texture":{"style":"watercolour"}}"##;
    assert!(serde_json::from_str::<Background>(bad).is_err());
}

#[test]
fn the_seed_is_0_and_left_out_unless_set() {
    assert_eq!(Background::default().texture.seed, 0);
    // A texture from before format 1.30 reads with seed 0, the sheet it was drawn with.
    let old = r##"{"water":"#112233","texture":{"strength":0.5,"stains":0.7}}"##;
    let background: Background = serde_json::from_str(old).unwrap();
    assert_eq!(background.texture.seed, 0);
    let mut c = canvas();
    c.background.water = Color::rgb(0xe8, 0xd8, 0xb0);
    let json = serde_json::to_string(&c).unwrap();
    assert!(!json.contains("seed"), "{json}");
}

#[test]
fn the_seed_round_trips() {
    let mut c = canvas();
    c.background.texture.seed = 3_141_592_653;
    let json = serde_json::to_string(&c).unwrap();
    assert!(json.contains("\"seed\":3141592653"), "{json}");
    let back: Canvas = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}

#[test]
fn a_random_seed_is_never_0_and_differs_from_one_roll_to_the_next() {
    use starscript_core::BackgroundTexture;
    let seeds: std::collections::HashSet<u32> =
        (0..64).map(|_| BackgroundTexture::random_seed()).collect();
    assert!(!seeds.contains(&0));
    // 64 rolls of 31 random bits: a repeat is all but impossible.
    assert!(seeds.len() > 60, "{}", seeds.len());
}

#[test]
fn the_clouds_style_and_its_settings_round_trip() {
    use starscript_core::BackgroundStyle;
    let mut c = canvas();
    let texture = &mut c.background.texture;
    texture.style = BackgroundStyle::Clouds;
    texture.cloud_detail = 0.78;
    texture.cloud_coverage = 1.6;
    texture.vignette_corners = 0.6;
    texture.vignette_mottle = 0.5;
    assert_eq!(texture.problem(), None);
    let json = serde_json::to_string(&c).unwrap();
    for field in [
        "\"style\":\"clouds\"",
        "\"cloud_detail\":0.78",
        "\"cloud_coverage\":1.6",
        "\"vignette_corners\":0.6",
        "\"vignette_mottle\":0.5",
    ] {
        assert!(json.contains(field), "{field} in {json}");
    }
    let back: Canvas = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}

#[test]
fn the_cloud_settings_and_wave_marks_are_left_out_unless_set() {
    // A background from before format 1.32 reads with the defaults and no wave marks.
    let old = r##"{"water":"#112233","texture":{"style":"paper","stains":0.7}}"##;
    let background: Background = serde_json::from_str(old).unwrap();
    let texture = &background.texture;
    assert_eq!((texture.cloud_detail, texture.cloud_coverage), (0.5, 1.0));
    assert_eq!(
        (texture.vignette_corners, texture.vignette_mottle),
        (0.0, 0.0)
    );
    assert_eq!(background.waves, None);
    let mut c = canvas();
    c.background.water = Color::rgb(0xe8, 0xd8, 0xb0);
    let json = serde_json::to_string(&c).unwrap();
    for field in ["cloud_", "vignette_corners", "vignette_mottle", "waves"] {
        assert!(!json.contains(field), "{field} in {json}");
    }
}

#[test]
fn wave_marks_round_trip_and_a_partial_block_takes_defaults() {
    use starscript_core::WaveMarks;
    let mut c = canvas();
    c.background.waves = Some(WaveMarks {
        color: Color::rgb(0x7f, 0x9a, 0x6c),
        opacity: 0.86,
        spacing: [376.0, 51.0],
        length: 69.0,
        height: 4.35,
        humps: 2.1,
        line_width: 4.86,
        jitter: 0.18,
        stagger: 0.42,
        pairs: 0.25,
        ..WaveMarks::default()
    });
    assert_eq!(c.background.problem(), None);
    let json = serde_json::to_string(&c).unwrap();
    assert!(json.contains("\"spacing\":[376.0,51.0]"), "{json}");
    let back: Canvas = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);

    let partial = r##"{"water":"#112233","waves":{"color":"#204060"}}"##;
    let background: Background = serde_json::from_str(partial).unwrap();
    let waves = background.waves.unwrap();
    assert_eq!(waves.color, Color::rgb(0x20, 0x40, 0x60));
    assert_eq!(waves.spacing, WaveMarks::default().spacing);
}

#[test]
fn out_of_range_cloud_settings_and_wave_marks_are_problems_and_the_command_refuses_them() {
    use starscript_core::{Command, Map, WaveMarks};
    let bad_textures: [fn(&mut starscript_core::BackgroundTexture); 5] = [
        |t| t.cloud_detail = 1.5,
        |t| t.cloud_coverage = 0.0,
        |t| t.cloud_coverage = 11.0,
        |t| t.vignette_corners = -0.1,
        |t| t.vignette_mottle = f32::NAN,
    ];
    let bad_waves: [fn(&mut WaveMarks); 6] = [
        |w| w.opacity = 1.5,
        |w| w.spacing = [0.0, 50.0],
        |w| w.spacing = [150.0, f32::INFINITY],
        |w| w.humps = 0.0,
        |w| w.line_width = 0.0,
        |w| w.jitter = -0.5,
    ];
    let mut backgrounds = Vec::new();
    for spoil in bad_textures {
        let mut background = Background::default();
        spoil(&mut background.texture);
        backgrounds.push(background);
    }
    for spoil in bad_waves {
        let mut waves = WaveMarks::default();
        spoil(&mut waves);
        backgrounds.push(Background {
            waves: Some(waves),
            ..Background::default()
        });
    }
    for background in backgrounds {
        assert!(background.problem().is_some(), "{background:?}");
        let mut map = Map::new(canvas());
        assert!(map.execute(&Command::SetBackground { background }).is_err());
    }
}
