//! The reference image: a picture under the Map for tracing, kept as Map-level state
//! (ADR 0030).

use starscript_core::file::MapFile;
use starscript_core::{
    Blob, Canvas, Command, CommandError, DefaultGroups, DistanceUnit, History, Map, MapTemplate,
    Op, ReferenceImage, ReferenceImageFormat, ReferencePlacement, Scale, export_view,
};

fn map() -> Map {
    Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)))
}

/// The start of a PNG file `width` by `height` pixels: the signature and the IHDR chunk, then
/// some bytes standing in for the image data. Core never decodes past the header.
fn png(width: u32, height: u32) -> Blob {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes.extend_from_slice(&[0xde, 0xad, 0xbe, 0xef]);
    bytes.extend_from_slice(b"rest of the image");
    Blob::new(bytes)
}

/// The start of a JPEG file `width` by `height` pixels: SOI, an APP0 segment, then a
/// baseline SOF0 frame header.
fn jpeg(width: u16, height: u16) -> Blob {
    let mut bytes = vec![0xff, 0xd8];
    bytes.extend_from_slice(&[0xff, 0xe0, 0x00, 0x10]);
    bytes.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    bytes.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08]);
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    bytes.extend_from_slice(&[0xff, 0xd9]);
    Blob::new(bytes)
}

fn placement() -> ReferencePlacement {
    ReferencePlacement {
        position: [40.0, -20.0],
        scale: 2.0,
        opacity: 0.6,
        ..ReferencePlacement::default()
    }
}

fn set(image: Blob) -> Command {
    Command::SetReferenceImage {
        image,
        placement: placement(),
    }
}

fn run(history: &mut History, map: &mut Map, command: &Command) {
    history.execute_step(map, command, vec![]).unwrap();
}

#[test]
fn a_new_map_has_no_reference_image() {
    assert!(map().reference_image().is_none());
    assert!(map().view().reference_image.is_none());
}

#[test]
fn the_pixel_size_is_read_from_the_header_without_decoding() {
    let image = ReferenceImage {
        image: png(300, 200),
        placement: placement(),
    };
    let header = image.header().unwrap();
    assert_eq!(header.format, ReferenceImageFormat::Png);
    assert_eq!((header.width, header.height), (300, 200));
    // Placed at its position, `scale` Canvas units per pixel.
    let rect = image.rect().unwrap();
    assert_eq!(rect.min, [40.0, -20.0]);
    assert_eq!(rect.max, [640.0, 380.0]);

    let image = ReferenceImage {
        image: jpeg(640, 480),
        placement: ReferencePlacement::default(),
    };
    let header = image.header().unwrap();
    assert_eq!(header.format, ReferenceImageFormat::Jpeg);
    assert_eq!((header.width, header.height), (640, 480));
}

#[test]
fn bytes_that_are_not_a_png_or_jpeg_are_refused() {
    let mut map = map();
    for bytes in [
        Blob::new(b"GIF89a not supported".to_vec()),
        Blob::new(Vec::new()),
        // A PNG signature with the header cut off.
        Blob::new(png(10, 10)[..12].to_vec()),
        // A PNG that claims no pixels.
        png(0, 10),
    ] {
        assert_eq!(
            map.execute(&set(bytes)),
            Err(CommandError::InvalidReferenceImage)
        );
    }
    assert!(map.reference_image().is_none());
}

#[test]
fn out_of_range_settings_are_refused() {
    let mut map = map();
    let bad = [
        ReferencePlacement {
            opacity: 1.5,
            ..placement()
        },
        ReferencePlacement {
            scale: 0.0,
            ..placement()
        },
        ReferencePlacement {
            position: [f64::NAN, 0.0],
            ..placement()
        },
    ];
    for placement in bad {
        let command = Command::SetReferenceImage {
            image: png(4, 4),
            placement,
        };
        assert!(matches!(
            map.execute(&command),
            Err(CommandError::InvalidReferencePlacement(_))
        ));
    }
    map.execute(&set(png(4, 4))).unwrap();
    assert!(matches!(
        map.execute(&Command::ScaleReferenceImage { scale: -1.0 }),
        Err(CommandError::InvalidReferencePlacement(_))
    ));
    assert!(matches!(
        map.execute(&Command::SetReferenceImageOpacity { opacity: -0.1 }),
        Err(CommandError::InvalidReferencePlacement(_))
    ));
    assert_eq!(map.reference_image().unwrap().placement, placement());
}

#[test]
fn editing_or_removing_needs_a_reference_image() {
    let mut map = map();
    for command in [
        Command::MoveReferenceImage {
            position: [1.0, 1.0],
        },
        Command::ScaleReferenceImage { scale: 2.0 },
        Command::SetReferenceImageOpacity { opacity: 0.5 },
        Command::RemoveReferenceImage,
    ] {
        assert_eq!(
            map.execute(&command),
            Err(CommandError::NoReferenceImage),
            "{command:?}"
        );
    }
}

#[test]
fn set_edit_and_remove_round_trip_through_undo_and_redo() {
    let mut map = map();
    let mut history = History::default();
    let mut states = vec![map.reference_image().cloned()];
    let commands = [
        set(png(300, 200)),
        Command::MoveReferenceImage {
            position: [5.0, 6.0],
        },
        Command::ScaleReferenceImage { scale: 0.5 },
        Command::SetReferenceImageOpacity { opacity: 0.25 },
        // Setting another image replaces the first one, settings and all.
        set(jpeg(64, 32)),
        Command::RemoveReferenceImage,
    ];
    for command in &commands {
        run(&mut history, &mut map, command);
        states.push(map.reference_image().cloned());
    }
    let edited = states[4].clone().unwrap();
    assert_eq!(edited.image, png(300, 200));
    assert_eq!(edited.placement.position, [5.0, 6.0]);
    assert_eq!(edited.placement.scale, 0.5);
    assert_eq!(edited.placement.opacity, 0.25);
    assert_eq!(states[5].as_ref().unwrap().image, jpeg(64, 32));
    assert!(states[6].is_none());

    for state in states.iter().rev().skip(1) {
        history.undo(&mut map).unwrap();
        assert_eq!(map.reference_image(), state.as_ref());
    }
    for state in states.iter().skip(1) {
        history.redo(&mut map).unwrap();
        assert_eq!(map.reference_image(), state.as_ref());
    }
    assert_eq!(
        history.undo_labels().collect::<Vec<_>>(),
        [
            "Set Reference Image",
            "Move Reference Image",
            "Scale Reference Image",
            "Change Reference Image Opacity",
            "Set Reference Image",
            "Remove Reference Image",
        ]
    );
}

#[test]
fn ops_round_trip_through_json_as_the_recovery_journal_writes_them() {
    let mut map = map();
    let ops = [
        Op::SetReferenceImage {
            image: Some(Box::new(ReferenceImage {
                image: png(3, 3),
                placement: placement(),
            })),
        },
        Op::SetReferencePlacement {
            placement: ReferencePlacement::default(),
        },
    ];
    for op in ops {
        let json = serde_json::to_string(&op).unwrap();
        assert_eq!(serde_json::from_str::<Op>(&json).unwrap(), op);
        map.apply(op).unwrap();
    }
    assert_eq!(
        map.reference_image().unwrap().placement,
        ReferencePlacement::default()
    );
}

#[test]
fn placing_an_image_that_is_not_there_is_an_op_error() {
    let mut map = map();
    assert!(
        map.apply(Op::SetReferencePlacement {
            placement: placement(),
        })
        .is_err()
    );
}

#[test]
fn save_then_load_gives_the_same_bytes_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.ssmap");
    let mut map = map();
    let mut history = History::default();
    run(&mut history, &mut map, &set(png(300, 200)));
    let (mut file, _) = MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.reference_image(), map.reference_image());

    // A settings change alone is saved, and so is a new image.
    run(
        &mut history,
        &mut map,
        &Command::SetReferenceImageOpacity { opacity: 0.9 },
    );
    file.save(&map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.reference_image(), map.reference_image());
    run(&mut history, &mut map, &set(jpeg(20, 10)));
    file.save(&map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.reference_image(), map.reference_image());

    // Save As keeps it, and removing it removes it from the file.
    let copy = dir.path().join("copy.ssmap");
    file.save_as(&copy, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&copy).unwrap();
    assert_eq!(reopened.reference_image(), map.reference_image());
    run(&mut history, &mut map, &Command::RemoveReferenceImage);
    file.save(&map, None).unwrap();
    let (_, reopened) = MapFile::open(&copy).unwrap();
    assert!(reopened.reference_image().is_none());
}

#[test]
fn a_file_with_unreadable_reference_image_bytes_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.ssmap");
    let mut map = map();
    map.execute(&set(png(8, 8))).unwrap();
    MapFile::create(&path, &map, None).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'reference_image_data'",
        [b"not an image".to_vec()],
    )
    .unwrap();
    drop(conn);
    assert!(MapFile::open(&path).is_err());
}

#[test]
fn export_leaves_the_reference_image_out() {
    let mut map = map();
    map.execute(&set(png(300, 200))).unwrap();
    assert!(map.view().reference_image.is_some());
    let exported = export_view(&map);
    assert!(exported.reference_image.is_none());
    // Everything else an export draws is the Map's.
    let mut view = map.view();
    view.reference_image = None;
    assert_eq!(exported, view);
}

#[test]
fn a_template_made_from_a_map_does_not_keep_its_reference_image() {
    let mut map = map();
    map.execute(&set(png(300, 200))).unwrap();
    let template = MapTemplate::from_map("Traced", &map, DefaultGroups::default());
    let new = template.new_map(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    assert!(new.reference_image().is_none());
}
