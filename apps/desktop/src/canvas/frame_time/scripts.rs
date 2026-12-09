//! Named interaction scripts for `--frame-time` (issue #245): a fixed sequence of edits, one per
//! frame, applied to a generated large Map. Everything but the new ids is deterministic, so runs
//! compare before and after a change.
//!
//! Each frame stands for one burst of input: one stretch of a brush stroke, one step of a drag
//! or one slider value. The harness times the edit, the scene rebuild and the GPU work apart.

use std::f64::consts::TAU;

use starscript_core::land::{self, BrushStroke};
use starscript_core::scatter::{ScatterBrush, ScatterStroke, Terrain, scatter_command};
use starscript_core::{
    Command, History, Id, Map, MultiPolygon, Node, ObjectKind, PickIndex, Point, Polygon, Rect,
    Roughness, RoughnessCache, Selection, ShoreKind, ShoreStyle, Stamp,
};
use starscript_render::View;

use super::{LANDMASSES, PHASE_FRAMES, TARGET};

/// Runs `command` on `map` as its own Undo step, the way the editor does. `what` says why it
/// cannot fail.
#[allow(
    clippy::expect_used,
    reason = "the harness aborts on a Command that should always apply"
)]
pub(super) fn run(map: &mut Map, command: &Command, what: &str) {
    History::default()
        .execute_step(map, command, Selection::default())
        .expect(what);
}

/// Frames of an interaction script, about a second and a half of dragging at 60 fps.
pub(super) const EDIT_FRAMES: usize = 90;

/// The Map-wide Roughness (amount, scale, seed) of the generated Map: rough enough to be a
/// worst case.
const ROUGHNESS: (f64, f64, u32) = (60.0, 200.0, 7);

/// Stamps moved per frame by `drag-stamps`.
const DRAGGED_STAMPS: usize = 2_000;

/// The landmass the edits work on, near the middle of the grid.
const TARGET_LANDMASS: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Script {
    PanZoom,
    Paint,
    Erase,
    DragLandmass,
    DragLandmassLake,
    DragStamps,
    Scatter,
    SliderAmount,
    SliderScale,
    SliderShore,
    SliderOutline,
    Marquee,
    Raise,
}

impl Script {
    pub(super) const ALL: [Script; 13] = [
        Script::PanZoom,
        Script::Paint,
        Script::Erase,
        Script::DragLandmass,
        Script::DragLandmassLake,
        Script::DragStamps,
        Script::Scatter,
        Script::SliderAmount,
        Script::SliderScale,
        Script::SliderShore,
        Script::SliderOutline,
        Script::Marquee,
        Script::Raise,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Script::PanZoom => "pan-zoom",
            Script::Paint => "paint",
            Script::Erase => "erase",
            Script::DragLandmass => "drag-landmass",
            Script::DragLandmassLake => "drag-landmass-lake",
            Script::DragStamps => "drag-stamps",
            Script::Scatter => "scatter",
            Script::SliderAmount => "slider-amount",
            Script::SliderScale => "slider-scale",
            Script::SliderShore => "slider-shore",
            Script::SliderOutline => "slider-outline",
            Script::Marquee => "marquee",
            Script::Raise => "raise",
        }
    }

    pub(super) fn parse(name: &str) -> Option<Script> {
        Script::ALL.into_iter().find(|script| script.name() == name)
    }

    /// Whether the script runs on a Map with a rough default coastline (every script but pan
    /// and zoom, which keeps the Map of issue #94).
    fn rough(self) -> bool {
        self != Script::PanZoom
    }

    /// Whether the script stands for a drag, a gesture the editor holds open, so the scene is
    /// live while it runs and settles after it.
    pub(super) fn live(self) -> bool {
        matches!(
            self,
            Script::DragLandmass | Script::DragLandmassLake | Script::DragStamps
        )
    }
}

/// The names of all scripts, for messages.
pub(super) fn names() -> String {
    Script::ALL
        .iter()
        .map(|script| script.name())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The Map a script runs on, with what the edits need to find.
pub(super) struct World {
    pub map: Map,
    pub cache: RoughnessCache,
    group: Id,
    landmasses: Vec<Id>,
    stamps: Vec<Id>,
    terrain: Terrain,
    pick: Option<PickIndex>,
    base_stamp: Stamp,
    /// The Raise stroke `raise` drags, which grows frame by frame as the tool's does.
    sculpt: Option<land::Sculpt>,
}

impl World {
    /// Wraps a generated Map: `group` holds its `landmasses`, then its Stamps. For a script
    /// that needs it, the Map gets a high Map-wide Roughness first.
    pub(super) fn new(mut map: Map, group: Id, landmasses: usize, script: Script) -> Self {
        let children = map.children(Some(group)).to_vec();
        let (land, stamps) = children.split_at(landmasses.min(children.len()));
        let (land, stamps) = (land.to_vec(), stamps.to_vec());
        if script == Script::DragLandmassLake {
            add_lake(&mut map, group, land.len());
        }
        if script.rough() {
            let (amount, scale, seed) = ROUGHNESS;
            run(
                &mut map,
                &Command::SetDefaultRoughness {
                    roughness: Roughness::new(amount, scale, seed),
                },
                "a valid Roughness",
            );
        }
        let base_stamp = stamps
            .first()
            .and_then(|&id| stamp_of(&map, id))
            .unwrap_or_default();
        let mut cache = RoughnessCache::new();
        let terrain = Terrain::of(&map, &mut cache);
        let pick = (script == Script::Marquee).then(|| PickIndex::build(&map, &mut cache));
        Self {
            map,
            cache,
            group,
            landmasses: land,
            stamps,
            terrain,
            pick,
            base_stamp,
            sculpt: None,
        }
    }

    fn target(&self) -> Id {
        self.landmasses[TARGET_LANDMASS.min(self.landmasses.len() - 1)]
    }
}

/// Radius of the Lake `drag-landmass-lake` puts inside the dragged landmass.
const LAKE_RADIUS: f64 = 400.0;

/// Puts a Lake inside the dragged landmass, in `group` after its `landmasses` and before its
/// Stamps, so the Lake is clipped to every landmass under it.
fn add_lake(map: &mut Map, group: Id, landmasses: usize) {
    let center = work_center();
    let ring = (0..256)
        .map(|i| {
            let t = f64::from(i) / 256.0 * TAU;
            [
                center[0] + LAKE_RADIUS * t.cos(),
                center[1] + LAKE_RADIUS * t.sin(),
            ]
        })
        .collect();
    run(
        map,
        &Command::CreateLake {
            id: Id::new(),
            parent: Some(group),
            index: Some(landmasses),
            geometry: MultiPolygon(vec![Polygon {
                exterior: ring,
                holes: Vec::new(),
            }]),
            fill: None,
        },
        "the Group takes a Lake",
    );
}

fn stamp_of(map: &Map, id: Id) -> Option<Stamp> {
    match map.node(id)? {
        Node::Object(object) => match &object.kind {
            ObjectKind::Stamp(stamp) => Some(stamp.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Where landmass `i` of the generated Map sits.
pub(super) fn center_of(i: usize) -> Point {
    [(i % 5) as f64 * 3_000.0, (i / 5) as f64 * 3_000.0]
}

/// The edited landmass's center.
fn work_center() -> Point {
    center_of(TARGET_LANDMASS.min(LANDMASSES - 1))
}

/// One frame of `raise`: Raise along the coast, as the tool does. Each frame extends the
/// stroke's field where it reaches and previews the whole stroke; the release commits it.
fn raise(world: &mut World, frame: usize, center: Point, target: Id) {
    let at = |t: f64| {
        [
            center[0] + 1_000.0 * (t * TAU * 0.5).cos(),
            center[1] + 1_000.0 * (t * TAU * 0.5).sin(),
        ]
    };
    let brush = land::SculptBrush {
        radius: 120.0,
        strength: 0.4,
        irregularity: 0.5,
        lower: false,
        seed: 7,
    };
    let selection = [target];
    let map = &world.map;
    let sculpt = world.sculpt.get_or_insert_with(|| {
        let mut sculpt = land::Sculpt::new(map, &selection, Some(world.group), brush, 1.0);
        sculpt.extend(map, &[at(0.0)]);
        sculpt
    });
    sculpt.extend(map, &[at((frame + 1) as f64 / EDIT_FRAMES as f64)]);
    let command = sculpt.command(
        map,
        &mut world.cache,
        &selection,
        Some(world.group),
        Id::new(),
    );
    if let Some(command) = command {
        let _ = land::preview_area(&world.map, &mut world.cache, &command);
        if frame + 1 == EDIT_FRAMES {
            run(&mut world.map, &command, "the stroke applies");
            world.sculpt = None;
        }
    }
}

/// The views a script renders, the first being the warm-up. Pan and zoom moves; the rest hold
/// one view framing the edited landmass (or, for the marquee, the whole Canvas).
pub(super) fn views(script: Script, canvas: [f64; 2]) -> Vec<View> {
    match script {
        Script::PanZoom => super::path(canvas),
        Script::Marquee => vec![View::fit(canvas, TARGET, 20.0)],
        _ => {
            let center = work_center();
            let zoom = f64::from(TARGET[1]) / 2_600.0;
            vec![View {
                origin: [
                    center[0] - f64::from(TARGET[0]) / (2.0 * zoom),
                    center[1] - f64::from(TARGET[1]) / (2.0 * zoom),
                ],
                zoom,
                size: TARGET,
            }]
        }
    }
}

/// How many frames the script measures.
pub(super) fn frames(script: Script) -> usize {
    match script {
        Script::PanZoom => 3 * PHASE_FRAMES,
        _ => EDIT_FRAMES,
    }
}

/// The edit of frame `frame` (counted from 0), applied to the Map. Pan and zoom changes
/// nothing, and the marquee only queries.
#[allow(clippy::expect_used, reason = "the layer exists")]
pub(super) fn edit(script: Script, frame: usize, world: &mut World) {
    let t = frame as f64 / EDIT_FRAMES as f64;
    let center = work_center();
    let target = world.target();
    match script {
        Script::PanZoom => {}
        Script::Paint | Script::Erase => {
            let erase = script == Script::Erase;
            // Paint along the coast, so the stroke extends the shore; erase along a circle
            // inside the land.
            let radius = if erase { 600.0 } else { 1_000.0 };
            let at = |t: f64| {
                [
                    center[0] + radius * (t * TAU * 0.5).cos(),
                    center[1] + radius * (t * TAU * 0.5).sin(),
                ]
            };
            // As the brush tool does: each frame previews the whole stroke so far, and only
            // the release, on the last frame, changes the Map (#696).
            let points: Vec<Point> = (0..=frame + 1)
                .map(|k| at(k as f64 / EDIT_FRAMES as f64))
                .collect();
            let tolerance = land::simplify_tolerance(120.0, 1.0);
            let stroke = BrushStroke {
                region: land::brush_region(&points, 120.0, tolerance),
                start: points[0],
                erase,
            };
            let selection: &[Id] = if erase { &[] } else { &[target] };
            let command = land::brush_command(
                &world.map,
                &mut world.cache,
                selection,
                Some(world.group),
                stroke,
                Id::new(),
            );
            if let Some(command) = command {
                let preview = land::preview_area(&world.map, &mut world.cache, &command);
                assert!(preview.is_some(), "the stroke changes land");
                if frame + 1 == EDIT_FRAMES {
                    run(&mut world.map, &command, "the stroke applies");
                }
            }
        }
        Script::Raise => raise(world, frame, center, target),
        Script::DragLandmass | Script::DragLandmassLake => {
            run(
                &mut world.map,
                &Command::Translate {
                    ids: vec![target],
                    offset: [6.0, 4.0],
                },
                "the landmass moves",
            );
        }
        Script::DragStamps => {
            for &id in world.stamps.iter().take(DRAGGED_STAMPS) {
                let Some(mut stamp) = stamp_of(&world.map, id) else {
                    continue;
                };
                stamp.position = [stamp.position[0] + 3.0, stamp.position[1] + 2.0];
                run(
                    &mut world.map,
                    &Command::SetStamp {
                        id,
                        stamp: Box::new(stamp),
                    },
                    "the Stamp moves",
                );
            }
        }
        Script::Scatter => {
            let points: Vec<Point> = (0..4)
                .map(|i| {
                    let t = t + i as f64 * 0.002;
                    [
                        center[0] - 900.0 + 1_800.0 * t,
                        center[1] + 500.0 * (t * TAU * 2.0).sin(),
                    ]
                })
                .collect();
            let brush = ScatterBrush {
                density: 40.0,
                ..ScatterBrush::default()
            };
            let command = scatter_command(
                &brush,
                ScatterStroke {
                    points: &points,
                    radius: 150.0,
                    parent: Some(world.group),
                    base: &world.base_stamp,
                    variants: &[],
                },
                &world.terrain,
                frame as u64,
                Id::new,
            );
            if let Some(command) = command {
                run(&mut world.map, &command, "the Stamps place");
            }
        }
        Script::SliderAmount | Script::SliderScale => {
            let (amount, scale, seed) = ROUGHNESS;
            let roughness = if script == Script::SliderAmount {
                Roughness::new(amount * (0.25 + 1.5 * t), scale, seed)
            } else {
                Roughness::new(amount, scale * (0.5 + 1.5 * t), seed)
            };
            run(
                &mut world.map,
                &Command::SetDefaultRoughness { roughness },
                "a valid Roughness",
            );
            // As the editor does: the outlines are computed on a thread of their own, and
            // frames draw the ones they had until they land.
            let rebuild = world.cache.rebuild(&world.map);
            if !rebuild.is_empty() {
                std::thread::spawn(move || rebuild.run(|| {}));
            }
        }
        Script::SliderShore | Script::SliderOutline => {
            let mut shore = ShoreStyle::landmass_gradient();
            shore.outline.width = 1.0 + 20.0 * t;
            // One Shore slider changes only the outline width (ADR 0021): its strokes keep
            // their paths, so only their widths change.
            if script == Script::SliderShore {
                shore.ripples.spacing = 8.0 + 40.0 * t;
                shore.shading.width = 10.0 + 120.0 * t;
            }
            run(
                &mut world.map,
                &Command::SetDefaultShore {
                    kind: ShoreKind::Landmass,
                    shore,
                },
                "a valid Shore style",
            );
        }
        Script::Marquee => {
            let Some(pick) = &world.pick else { return };
            // A rectangle dragged from the middle of the grid out to the whole Canvas.
            let reach = 1_000.0 + 14_000.0 * t;
            let rect = Rect {
                min: [6_000.0 - reach, 6_000.0 - reach],
                max: [6_000.0 + reach, 6_000.0 + reach],
            };
            std::hint::black_box(pick.intersecting(&rect));
        }
    }
}
