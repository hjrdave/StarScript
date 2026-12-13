//! Frames through the public API: geometry for each style, following the board, Commands
//! with undo and redo, and the Map file (ADR 0034).

use starscript_core::file::MapFile;
use starscript_core::{
    Affine, Canvas, Color, Command, CommandError, DistanceUnit, Frame, FrameCorners, FrameGeometry,
    FrameQuarterCircle, FrameRect, FrameStyle, History, Id, Map, Node, ObjectKind, Quadrant, Rect,
    Scale,
};

/// A Map with a non-square 400 by 300 Canvas.
fn map() -> Map {
    Map::new(Canvas::new(400, 300, Scale::new(1.0, DistanceUnit::Miles)))
}

const BOARD: Rect = Rect {
    min: [0.0, 0.0],
    max: [400.0, 300.0],
};

const INK: Color = Color::rgb(0x20, 0x10, 0x08);
const PAPER: Color = Color::rgb(0xf0, 0xe8, 0xd0);

fn frame(style: FrameStyle, corners: FrameCorners) -> Frame {
    Frame {
        inset: 10.0,
        width: 6.0,
        style,
        corners,
        color: INK,
        second_color: PAPER,
        ..Frame::default()
    }
}

fn rect(min: [f64; 2], max: [f64; 2]) -> Rect {
    Rect { min, max }
}

fn ink(min: [f64; 2], max: [f64; 2]) -> FrameRect {
    FrameRect {
        rect: rect(min, max),
        color: INK,
    }
}

fn frame_of(map: &Map, id: Id) -> &Frame {
    match map.node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Frame(frame) => frame,
            other => panic!("not a Frame: {other:?}"),
        },
        other => panic!("not an Object: {other:?}"),
    }
}

fn create(map: &mut Map, board: Option<Id>, frame: Frame) -> Id {
    let id = Id::new();
    map.execute(&Command::CreateFrame {
        id,
        parent: None,
        index: None,
        board,
        frame: Box::new(frame),
    })
    .unwrap();
    id
}

/// The band of a 6-wide Frame 10 in from the 400 by 300 board runs from 10 to 16 in from each
/// edge: x 10..16 and 384..390, y 10..16 and 284..290.
#[test]
fn a_line_frame_is_four_rects_that_turn_the_corners() {
    let geometry = frame(FrameStyle::Line, FrameCorners::None).geometry(BOARD);
    assert_eq!(
        geometry,
        FrameGeometry {
            rects: vec![
                ink([10.0, 10.0], [390.0, 16.0]),
                ink([384.0, 16.0], [390.0, 284.0]),
                ink([10.0, 284.0], [390.0, 290.0]),
                ink([10.0, 16.0], [16.0, 284.0]),
            ],
            quarter_circles: Vec::new(),
        }
    );
}

/// The thick line is the outer half of the band (3 wide), the thin line its inner quarter
/// (1.5 wide), with a gap of 1.5 between them.
#[test]
fn a_double_line_frame_has_a_thick_outer_and_thin_inner_line() {
    let geometry = frame(FrameStyle::DoubleLine, FrameCorners::None).geometry(BOARD);
    assert_eq!(
        geometry.rects,
        vec![
            ink([10.0, 10.0], [390.0, 13.0]),
            ink([387.0, 13.0], [390.0, 287.0]),
            ink([10.0, 287.0], [390.0, 290.0]),
            ink([10.0, 13.0], [13.0, 287.0]),
            ink([14.5, 14.5], [385.5, 16.0]),
            ink([384.0, 16.0], [385.5, 284.0]),
            ink([14.5, 284.0], [385.5, 285.5]),
            ink([14.5, 16.0], [16.0, 284.0]),
        ]
    );
}

#[test]
fn square_corners_stop_the_band() {
    let geometry = frame(FrameStyle::Line, FrameCorners::Square).geometry(BOARD);
    assert_eq!(
        geometry.rects,
        vec![
            ink([16.0, 10.0], [384.0, 16.0]),
            ink([384.0, 16.0], [390.0, 284.0]),
            ink([16.0, 284.0], [384.0, 290.0]),
            ink([10.0, 16.0], [16.0, 284.0]),
            ink([10.0, 10.0], [16.0, 16.0]),
            ink([384.0, 10.0], [390.0, 16.0]),
            ink([384.0, 284.0], [390.0, 290.0]),
            ink([10.0, 284.0], [16.0, 290.0]),
        ]
    );
    assert!(geometry.quarter_circles.is_empty());
}

#[test]
fn quarter_circle_corners_round_the_band_from_its_inner_corner() {
    let geometry = frame(FrameStyle::Line, FrameCorners::QuarterCircle).geometry(BOARD);
    assert_eq!(geometry.rects.len(), 4);
    assert_eq!(geometry.rects[0], ink([16.0, 10.0], [384.0, 16.0]));
    let corner = |center, quarter| FrameQuarterCircle {
        center,
        radius: 6.0,
        quarter,
        color: INK,
    };
    assert_eq!(
        geometry.quarter_circles,
        vec![
            corner([16.0, 16.0], Quadrant::TopLeft),
            corner([384.0, 16.0], Quadrant::TopRight),
            corner([384.0, 284.0], Quadrant::BottomRight),
            corner([16.0, 284.0], Quadrant::BottomLeft),
        ]
    );
}

/// Every style and corner on the non-square board, rounded, as one snapshot.
#[test]
fn every_style_matches_its_snapshot() {
    let styles = [
        FrameStyle::Line,
        FrameStyle::DoubleLine,
        FrameStyle::Checkered { block_length: 40.0 },
    ];
    let corners = [
        FrameCorners::None,
        FrameCorners::Square,
        FrameCorners::QuarterCircle,
    ];
    let r = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut out = String::new();
    for style in &styles {
        for corner in corners {
            let geometry = frame(style.clone(), corner).geometry(BOARD);
            out.push_str(&format!("{style:?} {corner:?}\n"));
            for piece in &geometry.rects {
                let (a, b) = (piece.rect.min, piece.rect.max);
                let color = if piece.color == INK { "ink" } else { "paper" };
                out.push_str(&format!(
                    "  rect {} {} {} {} {color}\n",
                    r(a[0]),
                    r(a[1]),
                    r(b[0]),
                    r(b[1])
                ));
            }
            for piece in &geometry.quarter_circles {
                out.push_str(&format!(
                    "  quarter {:?} r{} {:?}\n",
                    piece.center, piece.radius, piece.quarter
                ));
            }
        }
    }
    insta::assert_snapshot!(out);
}

/// The blocks of one side between the corner squares at 16 and 384 (x) or 284 (y), in
/// order, as (start, end, color): those along the top or bottom when `horizontal`, with their
/// top edge at `at`, otherwise those along a side with their left edge at `at`.
fn side_blocks(geometry: &FrameGeometry, horizontal: bool, at: f64) -> Vec<(f64, f64, Color)> {
    let (along, across, last) = if horizontal {
        (0, 1, 384.0)
    } else {
        (1, 0, 284.0)
    };
    let mut blocks: Vec<(f64, f64, Color)> = geometry
        .rects
        .iter()
        .map(|piece| (piece.rect, piece.color))
        .filter(|(r, _)| r.min[across] == at && r.min[along] >= 16.0 && r.max[along] <= last)
        .map(|(r, color)| (r.min[along], r.max[along], color))
        .collect();
    blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
    blocks
}

/// The top and bottom sides run 368 between the corner squares: 368 / 40 = 9.2, so 9 blocks.
/// The left and right run 268: 268 / 40 = 6.7, so 7 blocks (the nearest odd count).
#[test]
fn checker_blocks_fit_each_side_evenly_and_meet_at_the_corners() {
    let geometry = frame(
        FrameStyle::Checkered { block_length: 40.0 },
        FrameCorners::None,
    )
    .geometry(BOARD);
    let sides = [
        (side_blocks(&geometry, true, 10.0), 9, 368.0),
        (side_blocks(&geometry, true, 284.0), 9, 368.0),
        (side_blocks(&geometry, false, 10.0), 7, 268.0),
        (side_blocks(&geometry, false, 384.0), 7, 268.0),
    ];
    for (blocks, count, length) in sides {
        assert_eq!(blocks.len(), count, "{blocks:?}");
        let each = length / count as f64;
        assert_eq!(blocks[0].0, 16.0);
        assert_eq!(blocks[count - 1].1, 16.0 + length);
        for (i, &(start, end, color)) in blocks.iter().enumerate() {
            assert!(
                (end - start - each).abs() < 1e-9,
                "block {i}: {start}..{end}"
            );
            if i > 0 {
                assert_eq!(start, blocks[i - 1].1, "blocks leave no gap");
            }
            // Each side starts and ends in PAPER, so the INK corner squares continue the
            // alternation around the board.
            assert_eq!(color, if i % 2 == 0 { PAPER } else { INK }, "block {i}");
        }
    }
    let corners: Vec<&FrameRect> = geometry
        .rects
        .iter()
        .filter(|piece| piece.rect.width() == 6.0 && piece.rect.height() == 6.0)
        .collect();
    assert_eq!(corners.len(), 4);
    assert!(corners.iter().all(|piece| piece.color == INK));
    assert_eq!(geometry.rects.len(), 9 * 2 + 7 * 2 + 4);
}

#[test]
fn a_band_that_does_not_fit_has_no_geometry() {
    let wide = Frame {
        inset: 145.0,
        width: 6.0,
        ..Frame::default()
    };
    assert_eq!(wide.geometry(BOARD), FrameGeometry::default());
}

#[test]
fn a_frame_follows_its_board_when_the_board_is_resized() {
    let mut map = map();
    let id = create(&mut map, None, frame(FrameStyle::Line, FrameCorners::None));
    let before = map.frame_geometry(id).unwrap();
    assert_eq!(before.rects[0], ink([10.0, 10.0], [390.0, 16.0]));

    let canvas = map.primary_board();
    map.execute(&Command::ResizeBoard {
        id: canvas,
        origin: [-100.0, 50.0],
        width: 600,
        height: 200,
    })
    .unwrap();
    let after = map.frame_geometry(id).unwrap();
    let resized = rect([-100.0, 50.0], [500.0, 250.0]);
    assert_eq!(after, frame_of(&map, id).geometry(resized));
    assert_eq!(after.rects[0], ink([-90.0, 60.0], [490.0, 66.0]));
}

#[test]
fn a_frame_can_frame_an_artboard_and_frames_nothing_once_it_is_deleted() {
    let mut map = map();
    let board = Id::new();
    map.execute(&Command::CreateBoard {
        id: board,
        name: None,
        origin: [1000.0, 0.0],
        width: 200,
        height: 100,
        index: None,
    })
    .unwrap();
    let id = create(
        &mut map,
        Some(board),
        frame(FrameStyle::Line, FrameCorners::None),
    );
    let geometry = map.frame_geometry(id).unwrap();
    assert_eq!(geometry.rects[0], ink([1010.0, 10.0], [1190.0, 16.0]));

    // Making the Artboard the Canvas keeps the Frame on it.
    map.execute(&Command::SetPrimaryBoard { id: board })
        .unwrap();
    assert_eq!(map.frame_geometry(id), Some(geometry));

    let other = Id::new();
    map.execute(&Command::CreateBoard {
        id: other,
        name: None,
        origin: [0.0, 500.0],
        width: 50,
        height: 50,
        index: None,
    })
    .unwrap();
    let on_other = create(
        &mut map,
        Some(other),
        frame(FrameStyle::Line, FrameCorners::None),
    );
    map.execute(&Command::DeleteBoard { id: other }).unwrap();
    assert_eq!(map.frame_geometry(on_other), None);
}

#[test]
fn a_frame_on_an_unknown_board_is_refused() {
    let mut map = map();
    let missing = Id::new();
    let err = map
        .execute(&Command::CreateFrame {
            id: Id::new(),
            parent: None,
            index: None,
            board: Some(missing),
            frame: Box::new(Frame::default()),
        })
        .unwrap_err();
    assert!(
        matches!(err, CommandError::NoSuchBoard(id) if id == missing),
        "{err}"
    );
}

#[test]
fn an_invalid_frame_is_refused() {
    let mut map = map();
    let bad = Frame {
        width: -1.0,
        ..Frame::default()
    };
    let err = map
        .execute(&Command::CreateFrame {
            id: Id::new(),
            parent: None,
            index: None,
            board: None,
            frame: Box::new(bad.clone()),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::InvalidFrame { .. }), "{err}");

    let id = create(&mut map, None, Frame::default());
    let err = map
        .execute(&Command::SetFrame {
            id,
            frame: Box::new(bad),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::InvalidFrame { .. }), "{err}");
}

#[test]
fn a_new_frame_gets_a_numbered_name() {
    let mut map = map();
    let id = create(&mut map, None, Frame::default());
    match map.node(id) {
        Some(Node::Object(object)) => assert_eq!(object.name.as_deref(), Some("Frame 001")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn frame_commands_round_trip_through_undo_and_redo() {
    let mut map = map();
    let mut history = History::new(usize::MAX);
    let id = Id::new();
    let state = |map: &Map| (map.children(None).to_vec(), map.node(id).cloned());
    let empty = state(&map);

    let first = frame(FrameStyle::DoubleLine, FrameCorners::Square);
    history
        .execute_step(
            &mut map,
            &Command::CreateFrame {
                id,
                parent: None,
                index: None,
                board: None,
                frame: Box::new(first.clone()),
            },
            Vec::new(),
        )
        .unwrap();
    assert_eq!(frame_of(&map, id), &first);
    assert_eq!(history.undo_label(), Some("Add Frame"));
    let created = state(&map);

    let second = Frame {
        inset: 4.0,
        width: 12.0,
        opacity: 0.5,
        ..frame(
            FrameStyle::Checkered { block_length: 20.0 },
            FrameCorners::QuarterCircle,
        )
    };
    history
        .execute_step(
            &mut map,
            &Command::SetFrame {
                id,
                frame: Box::new(second.clone()),
            },
            Vec::new(),
        )
        .unwrap();
    assert_eq!(frame_of(&map, id), &second);
    assert_eq!(history.undo_label(), Some("Edit Frame"));
    let edited = state(&map);

    history
        .execute_step(&mut map, &Command::Delete { ids: vec![id] }, Vec::new())
        .unwrap();
    assert_eq!(map.node(id), None);

    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), edited);
    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), created);
    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), empty);
    history.redo(&mut map).unwrap();
    assert_eq!(state(&map), created);
    history.redo(&mut map).unwrap();
    assert_eq!(state(&map), edited);
    history.redo(&mut map).unwrap();
    assert_eq!(map.node(id), None);
}

#[test]
fn a_frame_survives_saving_and_opening() {
    let mut map = map();
    let board = Id::new();
    map.execute(&Command::CreateBoard {
        id: board,
        name: None,
        origin: [500.0, 0.0],
        width: 300,
        height: 200,
        index: None,
    })
    .unwrap();
    let saved = Frame {
        opacity: 0.75,
        ..frame(
            FrameStyle::Checkered { block_length: 12.5 },
            FrameCorners::QuarterCircle,
        )
    };
    let id = create(&mut map, Some(board), saved.clone());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("frames.ssmap");
    MapFile::create(&file, &map, None).unwrap();
    let (_, opened) = MapFile::open(&file).unwrap();
    assert_eq!(frame_of(&opened, id), &saved);
    assert_eq!(opened.node(id), map.node(id));
    assert_eq!(opened.frame_geometry(id), map.frame_geometry(id));
}

#[test]
fn a_frame_has_no_outline_to_move_or_transform() {
    let mut map = map();
    let id = create(&mut map, None, Frame::default());
    let before = map.node(id).cloned();
    assert!(
        map.execute(&Command::Translate {
            ids: vec![id],
            offset: [5.0, 5.0],
        })
        .is_err()
    );
    let doubled = Affine::rect_to_rect(&BOARD, &rect([0.0, 0.0], [800.0, 600.0]));
    assert!(
        map.execute(&Command::Transform {
            ids: vec![id],
            transform: doubled,
        })
        .is_err()
    );
    assert_eq!(map.node(id).cloned(), before);
}
