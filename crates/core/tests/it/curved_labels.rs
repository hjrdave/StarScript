//! Curved Labels: text along an arc or a curve given by points (issue 1143).

use std::f64::consts::PI;

use starscript_core::file::MapFile;
use starscript_core::{
    Align, Baseline, Canvas, Command, DistanceUnit, History, Id, Label, LabelStyles, Map,
    ResolvedLabel, Scale, TextLine,
};

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn map_with_label(label: Label) -> (Map, Id) {
    let mut map = Map::new(Canvas::new(
        2000,
        2000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let id = Id::new();
    map.execute(&Command::CreateLabel {
        id,
        parent: None,
        index: None,
        label: Box::new(Label {
            text: "Name".into(),
            ..label
        }),
    })
    .unwrap();
    (map, id)
}

#[test]
fn a_straight_baseline_places_glyph_middles_along_x() {
    let placed = Baseline::Straight.place(&[10.0, 20.0, 10.0], Align::Center, 5.0);
    let positions: Vec<_> = placed.iter().map(|g| g.position).collect();
    assert_eq!(positions, [[-15.0, 5.0], [0.0, 5.0], [15.0, 5.0]]);
    assert!(placed.iter().all(|g| g.rotation == 0.0));

    let left = Baseline::Straight.place(&[10.0, 20.0], Align::Left, 0.0);
    assert_eq!(left[0].position, [5.0, 0.0]);
    let right = Baseline::Straight.place(&[10.0, 20.0], Align::Right, 0.0);
    assert_eq!(right[1].position, [-10.0, 0.0]);
}

#[test]
fn an_arc_of_bend_one_sweeps_half_a_circle() {
    // Width 4π, bend 1: radius 4, the circle's center 4 below the line's middle.
    let advances = [PI, PI, PI, PI];
    let placed = Baseline::Arc { bend: 1.0 }.place(&advances, Align::Center, 0.0);
    // Glyph middles at arc lengths -1.5π, -0.5π, 0.5π, 1.5π: angles -3π/8, -π/8, π/8, 3π/8.
    for (glyph, angle) in placed.iter().zip([-3.0, -1.0, 1.0, 3.0]) {
        let angle = angle * PI / 8.0;
        let expected = [4.0 * angle.sin(), 4.0 - 4.0 * angle.cos()];
        assert!(close(glyph.position, expected), "{glyph:?}");
        assert!(near(glyph.rotation, angle.to_degrees()));
    }
    // Arching up: the ends sit lower (y down) than the middle, and lean outwards.
    assert!(placed[0].position[1] > placed[1].position[1]);
    assert!(placed[0].rotation < 0.0 && placed[3].rotation > 0.0);
}

#[test]
fn a_negative_bend_sags_down() {
    let placed = Baseline::Arc { bend: -0.5 }.place(&[10.0, 10.0, 10.0], Align::Center, 0.0);
    assert!(placed[0].position[1] < placed[1].position[1]);
    assert!(placed[0].rotation > 0.0 && placed[2].rotation < 0.0);
    assert!(close(placed[1].position, [0.0, 0.0]));
}

#[test]
fn a_point_curve_places_glyphs_by_arc_length_with_its_tangent() {
    // An L: 10 to the right, then 10 down.
    let curve = Baseline::Curve {
        points: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
    };
    let placed = curve.place(&[4.0, 4.0, 4.0, 4.0], Align::Center, 0.0);
    // Width 16 centered on length 20: middles at arc lengths 4, 8, 12 and 16.
    let positions: Vec<_> = placed.iter().map(|g| g.position).collect();
    let expected = [[4.0, 0.0], [8.0, 0.0], [10.0, 2.0], [10.0, 6.0]];
    for (got, want) in positions.iter().zip(expected) {
        assert!(close(*got, want), "{got:?} != {want:?}");
    }
    for (glyph, angle) in placed.iter().zip([0.0, 0.0, 90.0, 90.0]) {
        assert!(near(glyph.rotation, angle), "{glyph:?}");
    }

    let left = curve.place(&[2.0], Align::Left, 0.0);
    assert!(close(left[0].position, [1.0, 0.0]));
    let right = curve.place(&[2.0], Align::Right, 0.0);
    assert!(close(right[0].position, [10.0, 9.0]));
}

#[test]
fn a_line_offset_moves_glyphs_along_the_curve_s_normal() {
    let curve = Baseline::Curve {
        points: vec![[0.0, 0.0], [0.0, 10.0]],
    };
    // Heading down, the text's "below" is to the left (negative x).
    let placed = curve.place(&[2.0], Align::Center, 3.0);
    assert!(close(placed[0].position, [-3.0, 5.0]));
    assert!(near(placed[0].rotation, 90.0));
}

#[test]
fn text_longer_than_the_curve_runs_on_along_its_end_tangents() {
    let curve = Baseline::Curve {
        points: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
    };
    // Width 40 centered on length 20: middles at arc lengths -5, 5, 15, 25.
    let placed = curve.place(&[10.0, 10.0, 10.0, 10.0], Align::Center, 0.0);
    assert!(close(placed[0].position, [-5.0, 0.0]));
    assert!(near(placed[0].rotation, 0.0));
    assert!(close(placed[1].position, [5.0, 0.0]));
    assert!(close(placed[2].position, [10.0, 5.0]));
    assert!(close(placed[3].position, [10.0, 15.0]));
    assert!(near(placed[3].rotation, 90.0));
}

#[test]
fn a_resolved_label_places_glyphs_on_the_canvas() {
    let label = ResolvedLabel {
        position: [100.0, 50.0],
        rotation: 90.0,
        curve: Some(vec![[0.0, 0.0], [10.0, 0.0]]),
        ..ResolvedLabel::default()
    };
    let line = TextLine {
        advances: vec![2.0],
        offset: 0.0,
        top: -3.0,
        bottom: 1.0,
    };
    let placed = label.place_line(&line);
    // The curve's middle, (5, 0), turned a quarter clockwise about the position.
    assert!(close(placed[0].position, [100.0, 55.0]));
    assert!(near(placed[0].rotation, 90.0));
}

#[test]
fn the_baseline_is_the_curve_then_the_arch_then_straight() {
    let mut label = ResolvedLabel::default();
    assert_eq!(label.baseline(), Baseline::Straight);
    label.arch = 0.25;
    assert_eq!(label.baseline(), Baseline::Arc { bend: 0.25 });
    label.curve = Some(vec![[0.0, 0.0], [1.0, 1.0]]);
    assert_eq!(
        label.baseline(),
        Baseline::Curve {
            points: vec![[0.0, 0.0], [1.0, 1.0]]
        }
    );
}

#[test]
fn bounds_and_picking_follow_the_curve() {
    // A U: down, across, up. The middle of the U is empty.
    let label = ResolvedLabel {
        curve: Some(vec![[0.0, 0.0], [0.0, 100.0], [100.0, 100.0], [100.0, 0.0]]),
        ..ResolvedLabel::default()
    };
    let line = TextLine {
        advances: vec![10.0; 30],
        offset: 0.0,
        top: -4.0,
        bottom: 4.0,
    };
    let shape = label.shape(&[line]);
    let bounds = shape.bounds().unwrap();
    assert!(bounds.min[0] < 0.0 && bounds.min[0] > -10.0, "{bounds:?}");
    assert!(bounds.max[0] > 100.0 && bounds.max[0] < 110.0, "{bounds:?}");
    assert!(bounds.max[1] > 100.0 && bounds.max[1] < 110.0, "{bounds:?}");
    assert!(shape.contains([0.0, 52.0]));
    assert!(shape.contains([52.0, 101.0]));
    assert!(shape.contains([100.0, 22.0]));
    // Inside the straight text box's reach but off the curve.
    assert!(!shape.contains([50.0, 50.0]));
    assert!(!shape.contains([150.0, 0.0]));
}

#[test]
fn a_straight_label_s_shape_is_its_text_box() {
    let label = ResolvedLabel {
        position: [10.0, 10.0],
        ..ResolvedLabel::default()
    };
    let line = TextLine {
        advances: vec![10.0, 10.0],
        offset: 2.0,
        top: -5.0,
        bottom: 5.0,
    };
    let bounds = label.shape(&[line]).bounds().unwrap();
    assert!(close(bounds.min, [0.0, 5.0]), "{bounds:?}");
    assert!(close(bounds.max, [20.0, 15.0]), "{bounds:?}");
    assert!(label.shape(&[]).bounds().is_none());
}

#[test]
fn set_label_baseline_undoes_and_redoes() {
    let (mut map, id) = map_with_label(Label::default());
    let mut history = History::default();
    let curve = Baseline::Curve {
        points: vec![[0.0, 0.0], [50.0, -20.0], [100.0, 0.0]],
    };
    history
        .execute_step(
            &mut map,
            &Command::SetLabelBaseline {
                id,
                baseline: curve.clone(),
            },
            vec![],
        )
        .unwrap();
    assert_eq!(history.undo_label(), Some("Change Label Baseline"));
    assert_eq!(map.resolved_label(id).unwrap().baseline(), curve);

    history
        .execute_step(
            &mut map,
            &Command::SetLabelBaseline {
                id,
                baseline: Baseline::Arc { bend: -0.5 },
            },
            vec![],
        )
        .unwrap();
    assert_eq!(
        map.resolved_label(id).unwrap().baseline(),
        Baseline::Arc { bend: -0.5 }
    );

    history.undo(&mut map).unwrap();
    assert_eq!(map.resolved_label(id).unwrap().baseline(), curve);
    history.undo(&mut map).unwrap();
    assert_eq!(
        map.resolved_label(id).unwrap().baseline(),
        Baseline::Straight
    );
    history.redo(&mut map).unwrap();
    assert_eq!(map.resolved_label(id).unwrap().baseline(), curve);
}

#[test]
fn a_straight_baseline_on_an_arched_style_overrides_it() {
    let mut styles = LabelStyles::default().iter().cloned().collect::<Vec<_>>();
    styles[0].arch = 0.5;
    let styles = LabelStyles::new(styles);
    let label = Label::default();
    let straight = label.with_baseline(&styles, &Baseline::Straight);
    assert_eq!(straight.arch, Some(0.0));
    assert_eq!(straight.resolve(&styles).baseline(), Baseline::Straight);
    // Back to the style's own arch: no override.
    let arched = straight.with_baseline(&styles, &Baseline::Arc { bend: 0.5 });
    assert_eq!(arched.arch, None);
}

#[test]
fn bad_baselines_are_refused() {
    let (mut map, id) = map_with_label(Label::default());
    for baseline in [
        Baseline::Arc { bend: 2.0 },
        Baseline::Curve {
            points: vec![[0.0, 0.0]],
        },
        Baseline::Curve {
            points: vec![[1.0, 1.0], [1.0, 1.0]],
        },
        Baseline::Curve {
            points: vec![[0.0, 0.0], [f64::NAN, 1.0]],
        },
        // Finite points whose length overflows to infinity.
        Baseline::Curve {
            points: vec![[-f64::MAX, 0.0], [f64::MAX, 0.0]],
        },
    ] {
        let result = map.execute(&Command::SetLabelBaseline { id, baseline });
        assert!(result.is_err());
    }
}

#[test]
fn a_label_s_curve_overflowing_to_infinity_is_refused() {
    let label = Label {
        text: "Name".into(),
        curve: Some(vec![[-f64::MAX, 0.0], [f64::MAX, 0.0]]),
        ..Label::default()
    };
    assert!(label.problem().is_some());
}

#[test]
fn a_first_line_at_offset_zero_sits_on_the_curve() {
    // A V: every glyph middle of the first line lies on one of its two segments.
    let label = ResolvedLabel {
        curve: Some(vec![[0.0, 0.0], [30.0, 30.0], [60.0, 0.0]]),
        ..ResolvedLabel::default()
    };
    let line = TextLine {
        advances: vec![5.0; 12],
        offset: 0.0,
        top: -4.0,
        bottom: 1.0,
    };
    for glyph in label.place_line(&line) {
        let [x, y] = glyph.position;
        let on_curve = if x <= 30.0 { y - x } else { y - (60.0 - x) };
        assert!(on_curve.abs() < 1e-9, "{glyph:?}");
    }
}

#[test]
fn every_baseline_survives_a_save_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    for (k, baseline) in [
        Baseline::Straight,
        Baseline::Arc { bend: 0.4 },
        Baseline::Arc { bend: -0.25 },
        Baseline::Curve {
            points: vec![[0.0, 0.0], [40.0, 30.0], [80.0, 0.0]],
        },
    ]
    .into_iter()
    .enumerate()
    {
        let path = dir.path().join(format!("baseline-{k}.ssmap"));
        // Start arched, so a straight Baseline has an arch to override.
        let (mut map, id) = map_with_label(Label {
            arch: Some(0.5),
            ..Label::default()
        });
        map.execute(&Command::SetLabelBaseline {
            id,
            baseline: baseline.clone(),
        })
        .unwrap();
        assert_eq!(map.resolved_label(id).unwrap().baseline(), baseline);
        let (mut file, _) = MapFile::create(&path, &map, None).unwrap();
        file.save(&map, None).unwrap();

        let (_, reopened) = MapFile::open(&path).unwrap();
        assert_eq!(reopened.resolved_label(id).unwrap().baseline(), baseline);
    }
}
