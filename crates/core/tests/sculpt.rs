//! Raise and Lower (ADR 0024): soft Land Brush strokes that build land up or wear it down a
//! little with each pass, committed as one Command through the Paint and Erase rules.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::land::{Sculpt, SculptBrush, sculpt_command};
use starscript_core::{
    Canvas, Command, DistanceUnit, History, Id, Map, MultiPolygon, Node, Point, Polygon, Roughness,
    RoughnessCache, Scale, Selection,
};

const RADIUS: f64 = 40.0;

fn rect(min: Point, max: Point) -> Polygon {
    Polygon {
        exterior: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
        holes: Vec::new(),
    }
}

/// `rect` with a vertex every `step` along its edges, as a drawn coast has.
fn dense_rect(min: Point, max: Point, step: f64) -> Polygon {
    let corners = rect(min, max).exterior;
    let mut exterior = Vec::new();
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let pieces = (((b[0] - a[0]).abs() + (b[1] - a[1]).abs()) / step).round() as usize;
        for t in 0..pieces {
            let t = t as f64 / pieces as f64;
            exterior.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    Polygon {
        exterior,
        holes: Vec::new(),
    }
}

fn brush(lower: bool, irregularity: f64) -> SculptBrush {
    SculptBrush {
        radius: RADIUS,
        strength: 0.4,
        irregularity,
        lower,
        seed: 7,
    }
}

/// A Map with a "Land" Group, which strokes work in, holding a Landmass for each outline.
struct World {
    map: Map,
    history: History,
    cache: RoughnessCache,
    group: Id,
    land: Vec<Id>,
}

impl World {
    fn new(outlines: Vec<MultiPolygon>) -> Self {
        let mut map = Map::new(Canvas::new(
            1000,
            1000,
            Scale::new(1.0, DistanceUnit::Miles),
        ));
        let mut history = History::default();
        let group = Id::new();
        let mut step = |map: &mut Map, command: Command| {
            history
                .execute_step(map, &command, Selection::default())
                .unwrap();
        };
        step(
            &mut map,
            Command::CreateEmptyGroup {
                id: group,
                parent: None,
                index: None,
                name: "Land".into(),
            },
        );
        let mut land = Vec::new();
        for geometry in outlines {
            let id = Id::new();
            step(
                &mut map,
                Command::CreateLandmass {
                    id,
                    parent: Some(group),
                    index: None,
                    geometry,
                    fill: None,
                },
            );
            land.push(id);
        }
        Self {
            map,
            history,
            cache: RoughnessCache::new(),
            group,
            land,
        }
    }

    fn plan(&mut self, brush: SculptBrush, points: &[Point]) -> Option<Command> {
        sculpt_command(
            &self.map,
            &mut self.cache,
            &[],
            Some(self.group),
            brush,
            1.0,
            points,
            Id::new(),
        )
    }

    /// Runs the stroke as one Undo step; whether it changed anything.
    fn stroke(&mut self, brush: SculptBrush, points: &[Point]) -> bool {
        let Some(command) = self.plan(brush, points) else {
            return false;
        };
        if let Command::CreateLandmass { id, .. } = command {
            self.land.push(id);
        }
        self.history
            .execute_step(&mut self.map, &command, Selection::default())
            .unwrap();
        true
    }

    fn outline(&self, id: Id) -> MultiPolygon {
        match self.map.node(id) {
            Some(Node::Object(o)) => o.kind.geometry().cloned().unwrap(),
            _ => panic!("no Landmass {id:?}"),
        }
    }
}

/// `passes` passes back and forth between `a` and `b`, as a scrubbing drag.
fn scrub(a: Point, b: Point, passes: usize) -> Vec<Point> {
    (0..=passes)
        .map(|k| if k % 2 == 0 { a } else { b })
        .collect()
}

fn holes(outline: &MultiPolygon) -> usize {
    outline.0.iter().map(|part| part.holes.len()).sum()
}

fn points(outline: &MultiPolygon) -> usize {
    outline
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(<[Point]>::len)
        .sum()
}

#[test]
fn one_dab_on_open_water_makes_no_land_and_one_pass_makes_a_landmass() {
    let mut world = World::new(Vec::new());
    let smooth = brush(false, 0.0);
    assert!(world.plan(smooth, &[[500.0, 500.0]]).is_none(), "a click");
    let (a, b) = ([400.0, 500.0], [600.0, 500.0]);
    let height = |world: &mut World, passes| match world.plan(smooth, &scrub(a, b, passes)) {
        Some(Command::CreateLandmass { geometry, .. }) => {
            assert_eq!(geometry.0.len(), 1);
            assert!(geometry.contains([500.0, 500.0]));
            geometry.bounds().unwrap().height()
        }
        other => panic!("{passes} passes make a Landmass: {other:?}"),
    };
    let (one, two) = (height(&mut world, 1), height(&mut world, 2));
    // Clearly more than a sliver, most at the centre line, and passes add up.
    assert!(one > 0.25 * RADIUS, "{one}");
    assert!(one < two && two < 2.0 * RADIUS, "{one} {two}");
}

#[test]
fn passes_stop_growing_at_about_the_brush_footprint() {
    let mut world = World::new(Vec::new());
    let (a, b) = ([400.0, 500.0], [600.0, 500.0]);
    let height =
        |world: &mut World, passes| match world.plan(brush(false, 0.0), &scrub(a, b, passes)) {
            Some(Command::CreateLandmass { geometry, .. }) => geometry.bounds().unwrap().height(),
            other => panic!("{other:?}"),
        };
    let (some, many, more) = (
        height(&mut world, 4),
        height(&mut world, 9),
        height(&mut world, 20),
    );
    assert!(some < many && many <= more, "{some} {many} {more}");
    assert!(more < 2.0 * RADIUS, "{more}");
    assert!(more - many < 0.25 * RADIUS, "{many} {more}");
}

#[test]
fn one_pass_across_a_narrow_channel_bridges_it_with_a_neck_narrower_than_the_brush() {
    // One Landmass in two parts, with a channel 20 wide between them.
    let land = MultiPolygon(vec![
        rect([100.0, 100.0], [400.0, 900.0]),
        rect([420.0, 100.0], [900.0, 900.0]),
    ]);
    let mut world = World::new(vec![land]);
    let id = world.land[0];
    let stroke = [[330.0, 500.0], [490.0, 500.0]];
    assert!(world.stroke(brush(false, 0.0), &stroke));
    let after = world.outline(id);
    assert_eq!(after.0.len(), 1, "the parts are joined");
    // The neck, down the middle of the channel.
    let neck = (0..=160)
        .map(|k| [410.0, 420.0 + f64::from(k)])
        .filter(|&p| after.contains(p))
        .count();
    assert!(neck > 0 && f64::from(neck as u32) < 2.0 * RADIUS, "{neck}");
}

#[test]
fn raise_across_a_coast_moves_it_outward_only_inside_the_brush() {
    let coast = dense_rect([100.0, 100.0], [500.0, 900.0], 20.0);
    let old_vertices = coast.exterior.clone();
    let mut world = World::new(vec![MultiPolygon(vec![coast])]);
    let id = world.land[0];
    world
        .history
        .execute_step(
            &mut world.map,
            &Command::SetRoughness {
                ids: vec![id],
                roughness: Some(Roughness::new(6.0, 40.0, 3)),
            },
            Selection::default(),
        )
        .unwrap();
    let rough_before = world.cache.outline(&world.map, id).unwrap();
    let stroke = [[450.0, 500.0], [560.0, 500.0]];
    assert!(world.stroke(brush(false, 0.0), &stroke));
    let after = world.outline(id);
    assert_eq!(after.0.len(), 1);
    assert_eq!(holes(&after), 0);
    assert!(after.contains([508.0, 500.0]), "pushed out at the stroke");
    assert!(
        !after.contains([502.0, 500.0 + 1.5 * RADIUS]),
        "left alone past the brush"
    );
    // Every vertex away from the brush is an old one.
    let near = |p: Point| (p[1] - 500.0).abs() < RADIUS + 1.0 && p[0] > 400.0;
    for &p in after.0.iter().flat_map(Polygon::rings).flatten() {
        assert!(near(p) || old_vertices.contains(&p), "{p:?}");
    }
    // And the rough coast away from the stroke doesn't re-roll.
    let rough_after = world.cache.outline(&world.map, id).unwrap();
    let kept: Vec<Point> = rough_after
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .copied()
        .collect();
    let far = |p: &Point| (p[1] - 500.0).abs() > 2.0 * RADIUS;
    for p in rough_before
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .filter(|p| far(p))
    {
        assert!(kept.contains(p), "{p:?} re-rolled");
    }
}

#[test]
fn one_pass_of_lower_across_a_landmass_narrower_than_the_brush_splits_it_in_two() {
    // A strip 60 tall, under the brush's 80: its middle is 30 from the coast.
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 400.0],
        [900.0, 460.0],
    )])]);
    let id = world.land[0];
    let (a, b) = ([500.0, 330.0], [500.0, 530.0]);
    assert!(world.stroke(brush(true, 0.0), &scrub(a, b, 1)));
    let after = world.outline(id);
    assert_eq!(after.0.len(), 2, "{after:?}");
    assert!(!after.contains([500.0, 430.0]));
    assert!(after.contains([200.0, 430.0]) && after.contains([800.0, 430.0]));
}

#[test]
fn lower_deep_inside_land_cuts_a_lake_in_one_pass_but_not_a_click() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [900.0, 900.0],
    )])]);
    let id = world.land[0];
    assert!(world.plan(brush(true, 0.0), &[[500.0, 500.0]]).is_none());
    let (a, b) = ([400.0, 500.0], [600.0, 500.0]);
    assert!(world.stroke(brush(true, 0.0), &scrub(a, b, 1)));
    let after = world.outline(id);
    assert_eq!(holes(&after), 1);
    assert!(!after.contains([500.0, 500.0]));
}

#[test]
fn irregularity_zero_is_one_smooth_shape_and_more_gives_more_parts_and_specks() {
    let pieces = |irregularity: f64| {
        let mut world = World::new(Vec::new());
        // One pass, just past where land appears: there the noise decides the most.
        let stroke = scrub([300.0, 500.0], [700.0, 520.0], 1);
        let mut sculpt = Sculpt::new(
            &world.map,
            &[],
            Some(world.group),
            brush(false, irregularity),
            1.0,
        );
        sculpt.extend(&world.map, &stroke);
        let region = sculpt.region(&world.map, &mut world.cache, &[]);
        world.stroke(brush(false, irregularity), &stroke);
        region.0.len() + holes(&region)
    };
    assert_eq!(pieces(0.0), 1);
    assert!(pieces(1.0) > pieces(0.0), "{}", pieces(1.0));
}

#[test]
fn the_same_stroke_settings_and_seed_give_the_same_outline() {
    let run = || {
        let mut world = World::new(vec![MultiPolygon(vec![rect(
            [100.0, 100.0],
            [500.0, 500.0],
        )])]);
        let stroke = scrub([450.0, 300.0], [600.0, 380.0], 3);
        world.stroke(brush(false, 0.5), &stroke);
        world.outline(world.land[0])
    };
    let outline = run();
    assert_eq!(outline, run());
    let rounded: Vec<Vec<[f64; 2]>> = outline
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(|ring| {
            ring.iter()
                .map(|p| [(p[0] * 10.0).round() / 10.0, (p[1] * 10.0).round() / 10.0])
                .collect()
        })
        .collect();
    insta::assert_json_snapshot!(rounded);
}

#[test]
fn many_passes_keep_the_point_count_bounded() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [500.0, 500.0],
    )])]);
    let id = world.land[0];
    let stroke = scrub([450.0, 200.0], [560.0, 400.0], 3);
    let mut counts = Vec::new();
    for _ in 0..24 {
        world.stroke(brush(false, 0.5), &stroke);
        counts.push(points(&world.outline(id)));
    }
    let (early, late) = (counts[7], counts[23]);
    assert!(late < 400, "{counts:?}");
    assert!(late < early * 2, "{counts:?}");
}

#[test]
fn a_stroke_is_one_undo_step_that_restores_the_old_outline() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [500.0, 500.0],
    )])]);
    let id = world.land[0];
    let before = world.outline(id);
    let steps = world.history.undo_len();
    assert!(world.stroke(brush(false, 0.5), &scrub([450.0, 300.0], [600.0, 300.0], 3)));
    assert_eq!(world.history.undo_len(), steps + 1);
    assert_ne!(world.outline(id), before);
    world.history.undo(&mut world.map).unwrap();
    assert_eq!(world.outline(id), before);
    assert!(world.stroke(brush(true, 0.5), &scrub([300.0, 300.0], [300.0, 600.0], 5)));
    assert_eq!(world.history.undo_len(), steps + 1);
    world.history.undo(&mut world.map).unwrap();
    assert_eq!(world.outline(id), before);
}

#[test]
fn a_locked_landmass_refuses_the_stroke() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [500.0, 500.0],
    )])]);
    let id = world.land[0];
    world
        .history
        .execute_step(
            &mut world.map,
            &Command::SetLocked { id, locked: true },
            Selection::default(),
        )
        .unwrap();
    for lower in [false, true] {
        let command = world
            .plan(brush(lower, 0.0), &scrub([450.0, 300.0], [560.0, 300.0], 3))
            .expect("the stroke plans an edit of the locked Landmass");
        let refused = world
            .history
            .execute_step(&mut world.map, &command, Selection::default());
        assert!(refused.is_err(), "lower = {lower}");
    }
}

/// A Paint stroke that meets a straight coast between two of its vertices keeps the rough
/// coast away from it: the vertices the boolean drops along the straight are put back.
#[test]
fn a_paint_stroke_meeting_a_straight_coast_between_vertices_keeps_the_rest_of_it() {
    use starscript_core::land::{BrushStroke, brush_command, stroke_region};
    let coast = dense_rect([100.0, 100.0], [500.0, 900.0], 20.0);
    let mut world = World::new(vec![MultiPolygon(vec![coast])]);
    let id = world.land[0];
    world
        .history
        .execute_step(
            &mut world.map,
            &Command::SetRoughness {
                ids: vec![id],
                roughness: Some(Roughness::new(6.0, 40.0, 3)),
            },
            Selection::default(),
        )
        .unwrap();
    let before = world.cache.outline(&world.map, id).unwrap();
    let region = stroke_region(&[[450.0, 500.0], [560.0, 500.0]], 17.0);
    let c = brush_command(
        &world.map,
        &mut world.cache,
        &[],
        Some(world.group),
        BrushStroke {
            region,
            start: [450.0, 500.0],
            erase: false,
        },
        Id::new(),
    )
    .unwrap();
    world
        .history
        .execute_step(&mut world.map, &c, Selection::default())
        .unwrap();
    let after = world.cache.outline(&world.map, id).unwrap();
    let kept: Vec<Point> = after
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .copied()
        .collect();
    let lost = before
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .filter(|p| (p[1] - 500.0).abs() > 80.0 && !kept.contains(p))
        .count();
    assert_eq!(lost, 0);
}
