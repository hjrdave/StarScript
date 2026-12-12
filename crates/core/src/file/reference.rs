//! The reference image in a Map file (ADR 0030): its placement as JSON under the
//! `reference_image` meta key, and its encoded bytes as they are under `reference_image_data`.
//! A Map without one has neither key.

use rusqlite::{Connection, Transaction};

use crate::embedded::Blob;
use crate::reference::{ImageHeader, ReferenceImage, ReferencePlacement};

use super::FileError;
use super::sqlite::{read_meta, write_meta};

const PLACEMENT: &str = "reference_image";
const DATA: &str = "reference_image_data";

/// Reads the reference image, refusing one that is half there, out of range or not a PNG or
/// JPEG.
pub(super) fn read(conn: &Connection) -> Result<Option<ReferenceImage>, FileError> {
    let damaged = |why: String| FileError::Damaged(format!("the reference image: {why}"));
    let placement = read_meta::<String>(conn, PLACEMENT)?;
    let data = read_meta::<Vec<u8>>(conn, DATA)?;
    let (placement, data) = match (placement, data) {
        (None, None) => return Ok(None),
        (Some(placement), Some(data)) => (placement, data),
        _ => return Err(damaged("its settings or its bytes are missing".into())),
    };
    let placement: ReferencePlacement =
        serde_json::from_str(&placement).map_err(|err| damaged(err.to_string()))?;
    if let Some(problem) = placement.problem() {
        return Err(damaged(problem));
    }
    if ImageHeader::read(&data).is_none() {
        return Err(damaged("it is not a PNG or JPEG".into()));
    }
    Ok(Some(ReferenceImage {
        image: Blob::new(data),
        placement,
    }))
}

/// Writes what changed in the reference image since `saved`.
#[allow(clippy::expect_used, reason = "the placement serialises")]
pub(super) fn write(
    tx: &Transaction<'_>,
    image: Option<&ReferenceImage>,
    saved: Option<&ReferenceImage>,
) -> Result<(), FileError> {
    match image {
        None if saved.is_some() => {
            tx.execute("DELETE FROM meta WHERE key IN (?1, ?2)", [PLACEMENT, DATA])?;
        }
        None => {}
        Some(image) => {
            if saved.map(|saved| &saved.placement) != Some(&image.placement) {
                let json =
                    serde_json::to_string(&image.placement).expect("the placement serialises");
                write_meta(tx, PLACEMENT, &json)?;
            }
            if saved.map(|saved| &saved.image) != Some(&image.image) {
                write_meta(tx, DATA, &*image.image)?;
            }
        }
    }
    Ok(())
}
