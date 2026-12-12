//! Save, open and Command apply on a large Map (spec §11, ADR 0005).
//!
//! The Map has 100k Stamps and about 1M coastline vertices. Criterion posts the trend
//! numbers; afterwards a guard times save and open once and fails above 2× their targets, so
//! the nightly run breaks only on a real regression. `STARSCRIPT_BENCH_SCALE` (default 1.0)
//! shrinks the Map for quick local runs, and turns the guard off below 1.0.
//!
//! `move_nodes_big_coastline` times dragging one node of a 50k-point coastline, which a drag
//! runs every frame. Its ring keeps full size at any scale. Time it alone with
//! `STARSCRIPT_BENCH_SCALE=0.01 cargo bench -p starscript-core --bench large_map -- move_nodes`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::f64::consts::TAU;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use criterion::{BatchSize, Criterion};
use starscript_core::file::MapFile;
use starscript_core::land::move_nodes;
use starscript_core::{
    AssetRef, Canvas, Command, DistanceUnit, Group, Id, Landmass, Map, MultiPolygon, Node, NodeRef,
    Object, ObjectKind, Op, PlacedStamp, Polygon, Scale, Stamp, Subtree,
};

const STAMPS: usize = 100_000;
const LANDMASSES: usize = 20;
const VERTICES_PER_LANDMASS: usize = 50_000;

/// ADR 0005 targets.
const SAVE_TARGET: Duration = Duration::from_millis(200);
/// Reading the file is the part of open-to-interactive that lives in the core.
const OPEN_TARGET: Duration = Duration::from_secs(3);

struct Fixture {
    map: Map,
    bench_group: Id,
    coast: Id,
}

fn scale() -> f64 {
    std::env::var("STARSCRIPT_BENCH_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0)
}

fn coastline(center: [f64; 2], vertices: usize) -> MultiPolygon {
    let ring = (0..vertices)
        .map(|i| {
            let t = i as f64 / vertices as f64 * TAU;
            let r = 1_000.0 + 40.0 * (t * 37.0).sin();
            [center[0] + r * t.cos(), center[1] + r * t.sin()]
        })
        .collect();
    MultiPolygon(vec![Polygon {
        exterior: ring,
        holes: Vec::new(),
    }])
}

fn insert(map: &mut Map, parent: Option<Id>, node: Node) -> Id {
    let id = Id::new();
    let index = map.children(parent).len();
    map.apply(Op::Insert {
        parent,
        index,
        subtree: Subtree {
            id,
            node,
            children: Vec::new(),
        },
    })
    .unwrap();
    id
}

fn placed(count: usize) -> Vec<PlacedStamp> {
    let asset = AssetRef::new("bench", "peak").unwrap();
    (0..count)
        .map(|i| PlacedStamp {
            id: Id::new(),
            name: None,
            stamp: Stamp::new(
                asset.clone(),
                [(i % 400) as f64 * 20.0, (i / 400) as f64 * 20.0],
            ),
        })
        .collect()
}

fn fixture(scale: f64) -> Fixture {
    let mut map = Map::new(Canvas::new(
        16_384,
        16_384,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let bench_group = insert(&mut map, None, Node::Group(Group::new("Bench")));
    let mut coast = bench_group;
    for i in 0..LANDMASSES {
        let geometry = coastline(
            [(i % 5) as f64 * 3_000.0, (i / 5) as f64 * 3_000.0],
            (VERTICES_PER_LANDMASS as f64 * scale) as usize,
        );
        let object = Object::new(ObjectKind::Landmass(Landmass {
            geometry,
            ..Default::default()
        }));
        coast = insert(&mut map, Some(bench_group), Node::Object(object));
    }
    map.execute(&Command::PlaceStamps {
        parent: Some(bench_group),
        stamps: placed((STAMPS as f64 * scale) as usize),
    })
    .unwrap();
    Fixture {
        map,
        bench_group,
        coast,
    }
}

fn saved(dir: &Path, map: &Map) -> PathBuf {
    let path = dir.join("large.ssmap");
    MapFile::create(&path, map, None).unwrap();
    path
}

fn nudge(coast: Id) -> Command {
    Command::Translate {
        ids: vec![coast],
        offset: [1.0, 0.0],
    }
}

fn benches(
    c: &mut Criterion,
    Fixture {
        map,
        bench_group,
        coast,
    }: &Fixture,
    path: &Path,
) {
    let (bench_group, coast) = (*bench_group, *coast);
    let mut group = c.benchmark_group("large_map");
    group.sample_size(10);

    group.bench_function("save_full", |b| {
        let target = path.with_file_name("full.ssmap");
        b.iter(|| MapFile::create(&target, black_box(map), None).unwrap());
    });
    group.bench_function("save_incremental", |b| {
        let (mut file, mut edited) = MapFile::open(path).unwrap();
        b.iter(|| {
            edited.execute(&nudge(coast)).unwrap();
            file.save(black_box(&edited), None).unwrap()
        });
    });
    group.bench_function("open", |b| {
        b.iter(|| MapFile::open(black_box(path)).unwrap());
    });
    group.bench_function("apply_translate_coastline", |b| {
        let mut edited = map.clone();
        b.iter(|| edited.execute(&nudge(coast)).unwrap());
    });
    group.bench_function("apply_place_100_stamps", |b| {
        let mut edited = map.clone();
        b.iter_batched(
            || placed(100),
            |stamps| {
                edited
                    .execute(&Command::PlaceStamps {
                        parent: Some(bench_group),
                        stamps,
                    })
                    .unwrap()
            },
            BatchSize::SmallInput,
        );
    });
    group.bench_function("move_nodes_big_coastline", |b| {
        let coast = coastline([0.0, 0.0], VERTICES_PER_LANDMASS);
        let middle = NodeRef {
            part: 0,
            ring: 0,
            index: VERTICES_PER_LANDMASS / 2,
        };
        b.iter(|| move_nodes(black_box(&coast), &[middle], [3.0, 0.0]).unwrap());
    });
    group.finish();
}

/// Times one save after a small edit and one open, and fails above 2× their targets.
fn guard(path: &Path, coast: Id) {
    let (mut file, mut edited) = MapFile::open(path).unwrap();
    edited.execute(&nudge(coast)).unwrap();
    let started = Instant::now();
    file.save(&edited, None).unwrap();
    let save = started.elapsed();

    let started = Instant::now();
    black_box(MapFile::open(path).unwrap());
    let open = started.elapsed();

    println!(
        "guard: save {save:?} (target {SAVE_TARGET:?}), open {open:?} (target {OPEN_TARGET:?})"
    );
    let mut failed = false;
    for (name, took, target) in [("save", save, SAVE_TARGET), ("open", open, OPEN_TARGET)] {
        if took > target * 2 {
            eprintln!("error: {name} took {took:?}, over 2x the {target:?} target");
            failed = true;
        }
    }
    if failed {
        std::process::exit(1);
    }
}

fn main() {
    let scale = scale();
    let fixture = fixture(scale);
    let dir = tempfile::tempdir().unwrap();
    let path = saved(dir.path(), &fixture.map);

    let mut criterion = Criterion::default().configure_from_args();
    benches(&mut criterion, &fixture, &path);
    criterion.final_summary();
    if scale >= 1.0 {
        guard(&path, fixture.coast);
    }
}
