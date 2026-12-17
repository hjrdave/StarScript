//! The Frame: a decorative border around the Canvas, kept as Map-level state (ADR 0041).

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Color, Command, CommandError, DistanceUnit, Frame, FrameMargin, FrameStyle, History,
    Map, Scale,
};

fn map() -> Map {
    Map::new(Canvas::new(
        3600,
        2400,
        Scale::new(1.0, DistanceUnit::Miles),
    ))
}

fn set(frame: Option<Frame>) -> Command {
    Command::SetFrame {
        frame: frame.map(Box::new),
    }
}

#[test]
fn every_style_draws_finite_shapes_inside_the_canvas() {
    let map = map();
    for style in FrameStyle::ALL {
        let frame = Frame::preset(style, map.canvas());
        let geometry = frame.geometry(map.canvas()).unwrap();
        assert!(geometry.margin.is_some(), "{style:?}");
        assert!(!geometry.band.is_empty(), "{style:?}");
        for [x, y] in geometry.band.iter().flat_map(|p| p.rings.iter().flatten()) {
            assert!(
                (0.0..=3600.0).contains(x) && (0.0..=2400.0).contains(y),
                "{style:?}: {x}, {y}"
            );
        }
    }
}

#[test]
fn a_band_that_does_not_fit_draws_nothing() {
    let map = map();
    let frame = Frame {
        inset: 1200.0,
        ..Frame::default()
    };
    assert_eq!(frame.geometry(map.canvas()), None);
}

#[test]
fn opacity_fades_the_band_but_not_the_margin() {
    let map = map();
    let frame = Frame {
        opacity: 0.0,
        margin: FrameMargin::Color {
            color: Color::WHITE,
        },
        ..Frame::default()
    };
    let geometry = frame.geometry(map.canvas()).unwrap();
    assert_eq!(geometry.margin.unwrap().color, Color::WHITE);
    assert!(geometry.band.iter().all(|piece| piece.color.a == 0));
}

#[test]
fn setting_and_removing_a_frame_undoes_and_redoes() {
    let mut map = map();
    let mut history = History::new(usize::MAX);
    let frame = Frame::preset(FrameStyle::Rope, map.canvas());
    for next in [Some(frame.clone()), None] {
        history.execute_step(&mut map, &set(next), vec![]).unwrap();
    }
    assert_eq!(map.frame(), None);
    history.undo(&mut map).unwrap();
    assert_eq!(map.frame(), Some(&frame));
    history.undo(&mut map).unwrap();
    assert_eq!(map.frame(), None);
    history.redo(&mut map).unwrap();
    assert_eq!(map.frame(), Some(&frame));
}

#[test]
fn an_invalid_frame_is_refused() {
    let mut map = map();
    let bad = Frame {
        width: -1.0,
        ..Frame::default()
    };
    let err = map.execute(&set(Some(bad))).unwrap_err();
    assert!(matches!(err, CommandError::InvalidFrame(_)), "{err}");
}

#[test]
fn a_frame_survives_saving_and_removing_it_clears_the_file() {
    let mut map = map();
    let frame = Frame::preset(FrameStyle::Waves, map.canvas());
    map.execute(&set(Some(frame.clone()))).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (mut file, mut opened) = MapFile::open(&path).unwrap();
    assert_eq!(opened.frame(), Some(&frame));
    opened.execute(&set(None)).unwrap();
    file.save(&opened, None).unwrap();
    drop(file);
    assert_eq!(MapFile::open(&path).unwrap().1.frame(), None);
}
