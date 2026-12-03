//! Writes starting inputs for the fuzz targets into `fuzz/corpus/<target>/`. Random bytes rarely
//! get past SQLite's header or a PNG signature, so the fuzzer starts from real Map files and art
//! and mutates those.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a developer tool that may panic on failure"
)]

use std::fs;
use std::path::{Path, PathBuf};

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, DistanceUnit, Group, Id, Label, Lake, Landmass, Map, MultiPolygon, Node, Object,
    ObjectKind, Op, Polygon, River, RiverPoint, Scale, Stamp, Subtree,
};

fn main() {
    let fuzz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = fuzz.parent().unwrap().to_path_buf();

    let maps = fuzz.join("corpus/open_map");
    fs::create_dir_all(&maps).unwrap();
    MapFile::create(maps.join("empty.ssmap"), &Map::new(canvas()), None).unwrap();
    MapFile::create(
        maps.join("sample.ssmap"),
        &sample_map(),
        Some(&[0x89, b'P', b'N', b'G']),
    )
    .unwrap();

    let blobs = fuzz.join("corpus/outline_blob");
    fs::create_dir_all(&blobs).unwrap();
    fs::write(blobs.join("triangle"), outline_blob(&[&[&TRIANGLE]])).unwrap();
    fs::write(
        blobs.join("with_hole"),
        outline_blob(&[&[&SQUARE, &TRIANGLE], &[&TRIANGLE]]),
    )
    .unwrap();

    let art = fuzz.join("corpus/art_bytes");
    fs::create_dir_all(&art).unwrap();
    copy_some(&repo.join("apps/desktop/icons"), "svg", 8, &art);
    copy_some(&repo.join("assets"), "png", 4, &art);

    println!("seeds written under {}", fuzz.join("corpus").display());
}

const TRIANGLE: [[f64; 2]; 3] = [[10.0, 10.0], [20.0, 10.0], [15.0, 20.0]];
const SQUARE: [[f64; 2]; 4] = [[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [0.0, 80.0]];

fn canvas() -> Canvas {
    Canvas::new(1024, 768, Scale::new(1.0, DistanceUnit::Miles))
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

fn object(kind: ObjectKind) -> Node {
    Node::Object(Object::new(kind))
}

/// A small Map with one of each common kind of Object, nested in Layers.
fn sample_map() -> Map {
    let mut map = Map::new(canvas());
    let land = insert(&mut map, None, Node::Group(Group::new("Land")));
    let outline = MultiPolygon(vec![Polygon {
        exterior: SQUARE.to_vec(),
        holes: vec![TRIANGLE.to_vec()],
    }]);
    insert(
        &mut map,
        Some(land),
        object(ObjectKind::Landmass(Landmass {
            geometry: outline.clone(),
            ..Default::default()
        })),
    );
    insert(
        &mut map,
        Some(land),
        object(ObjectKind::Lake(Lake {
            geometry: outline,
            ..Default::default()
        })),
    );
    insert(
        &mut map,
        Some(land),
        object(ObjectKind::River(Box::new(River::new(vec![
            RiverPoint::new([5.0, 5.0], 2.0),
            RiverPoint::new([60.0, 40.0], 4.0),
        ])))),
    );
    let assets = insert(&mut map, None, Node::Group(Group::new("Assets")));
    insert(
        &mut map,
        Some(assets),
        object(ObjectKind::Stamp(Stamp::default())),
    );
    insert(
        &mut map,
        Some(assets),
        object(ObjectKind::Label(Box::new(Label {
            text: "Ærendál".into(),
            position: [50.0, 40.0],
            ..Label::default()
        }))),
    );
    map
}

/// The outline blob layout: little-endian `u32` counts of polygons, rings and points, then
/// each point as two `f64`s.
fn outline_blob(polygons: &[&[&[[f64; 2]]]]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(polygons.len() as u32).to_le_bytes());
    for rings in polygons {
        out.extend_from_slice(&(rings.len() as u32).to_le_bytes());
        for ring in *rings {
            out.extend_from_slice(&(ring.len() as u32).to_le_bytes());
            for [x, y] in *ring {
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
            }
        }
    }
    out
}

/// Copies up to `count` of the smallest files with this extension under `dir` into `to`.
fn copy_some(dir: &Path, extension: &str, count: usize, to: &Path) {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == extension) {
                found.push((entry.metadata().unwrap().len(), path));
            }
        }
    }
    found.sort();
    for (_, path) in found.into_iter().take(count) {
        fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
    }
}
