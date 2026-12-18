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

/// Whether `[x, y]` lies in the band of `frame` on a `width` by `height` Canvas: no further out
/// than the inset, and no further in than the band's inner edge.
fn in_band(frame: &Frame, [width, height]: [f64; 2], [x, y]: [f64; 2]) -> bool {
    let near = 1e-6;
    let (outer, inner) = (frame.inset - near, frame.inset + frame.width + near);
    let inside_outer = x >= outer && x <= width - outer && y >= outer && y <= height - outer;
    let inside_inner = x > inner && x < width - inner && y > inner && y < height - inner;
    inside_outer && !inside_inner
}

/// Whether `[x, y]` lies in a corner of the styles whose corners reach in past the band: the
/// stepped and scooped corners, and the Rope's corner rings.
fn in_corner(frame: &Frame, [width, height]: [f64; 2], [x, y]: [f64; 2]) -> bool {
    let stepped = matches!(
        frame.style,
        FrameStyle::SteppedCorners | FrameStyle::ScoopedCorners | FrameStyle::Rope
    );
    let reach = frame.inset + 3.6 * frame.width;
    let near = |v: f64, side: f64| v <= reach || v >= side - reach;
    stepped && near(x, width) && near(y, height)
}

#[test]
fn every_style_draws_finite_shapes_inside_its_band() {
    // A Canvas that isn't square, so the long and short sides both get checked.
    let map = map();
    for style in FrameStyle::ALL {
        let frame = Frame::preset(style, map.canvas());
        let geometry = frame.geometry(map.canvas()).unwrap();
        assert!(geometry.margin.is_some(), "{style:?}");
        assert!(!geometry.band.is_empty(), "{style:?}");
        for &[x, y] in geometry.band.iter().flat_map(|p| p.rings.iter().flatten()) {
            assert!(x.is_finite() && y.is_finite(), "{style:?}");
            assert!(
                in_band(&frame, [3600.0, 2400.0], [x, y])
                    || in_corner(&frame, [3600.0, 2400.0], [x, y]),
                "{style:?}: {x}, {y}"
            );
        }
    }
}

#[test]
fn the_margin_runs_from_the_canvas_edge_to_the_band_s_inner_edge() {
    let map = map();
    let frame = Frame::preset(FrameStyle::Line, map.canvas());
    let margin = frame.geometry(map.canvas()).unwrap().margin.unwrap();
    let points: Vec<[f64; 2]> = margin.rings.iter().flatten().copied().collect();
    let extent = |axis: usize| {
        points
            .iter()
            .map(|p| p[axis])
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    assert_eq!(extent(0), (0.0, 3600.0));
    assert_eq!(extent(1), (0.0, 2400.0));
    // Its hole is the band's inner edge, so nothing inside the band is covered.
    let inner = Frame {
        inset: 0.0,
        width: frame.inset + frame.width,
        ..frame.clone()
    };
    assert!(
        points.iter().all(|&p| in_band(&inner, [3600.0, 2400.0], p)),
        "{points:?}"
    );
    assert!(points.contains(&[frame.inset + frame.width, frame.inset + frame.width]));
}

#[test]
fn the_frame_follows_the_canvas_when_it_is_resized() {
    let mut map = map();
    let frame = Frame::preset(FrameStyle::Line, map.canvas());
    map.execute(&set(Some(frame.clone()))).unwrap();
    map.execute(&Command::ResizeCanvas {
        origin: [0.0, 0.0],
        width: 1000,
        height: 800,
    })
    .unwrap();
    let geometry = map.frame().unwrap().geometry(map.canvas()).unwrap();
    for &point in geometry.band.iter().flat_map(|p| p.rings.iter().flatten()) {
        assert!(in_band(&frame, [1000.0, 800.0], point), "{point:?}");
    }
    let far = geometry
        .band
        .iter()
        .flat_map(|p| p.rings.iter().flatten())
        .fold(0.0_f64, |far, p| far.max(p[0]));
    assert_eq!(far, 1000.0 - frame.inset);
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
