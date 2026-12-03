//! The decoders the `fuzzing` feature exposes to the fuzz targets in `fuzz/`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::{BlobError, decode_outline_blob};
use starscript_core::{MultiPolygon, Polygon};

/// The outline blob layout: little-endian `u32` counts of polygons, rings and points, then
/// each point as two `f64`s.
fn blob(polygons: &[&[&[[f64; 2]]]]) -> Vec<u8> {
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

#[test]
fn a_well_formed_blob_decodes_to_its_outline() {
    let exterior = [[0.0, 0.0], [10.0, 0.0], [5.0, 8.0]];
    let hole = [[4.0, 1.0], [6.0, 1.0], [5.0, 3.0]];
    let decoded = decode_outline_blob(&blob(&[&[&exterior, &hole]])).unwrap();
    assert_eq!(
        decoded,
        MultiPolygon(vec![Polygon {
            exterior: exterior.to_vec(),
            holes: vec![hole.to_vec()],
        }])
    );
}

#[test]
fn damaged_blobs_are_errors_not_panics() {
    let ring = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    let good = blob(&[&[&ring]]);
    assert!(matches!(
        decode_outline_blob(&good[..good.len() - 1]),
        Err(BlobError::EndsEarly)
    ));
    let mut huge_count = good.clone();
    huge_count[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(decode_outline_blob(&huge_count).is_err());
    assert!(matches!(
        decode_outline_blob(&blob(&[&[&[[f64::NAN, 0.0]]]])),
        Err(BlobError::NotFinite)
    ));
    assert!(decode_outline_blob(&[]).is_err());
}
