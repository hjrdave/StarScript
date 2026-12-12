//! The Commands that set, place and remove the reference image (ADR 0030).

use crate::embedded::Blob;
use crate::map::Map;
use crate::op::Op;
use crate::reference::{ImageHeader, ReferenceImage, ReferencePlacement};

use super::{Command, CommandError};

/// [`Command::compile`] for the reference image Commands.
pub(super) fn compile(command: &Command, map: &Map) -> Result<Vec<Op>, CommandError> {
    match command {
        Command::SetReferenceImage { image, placement } => set_reference_image(image, placement),
        Command::MoveReferenceImage { position } => {
            place_reference_image(map, |p| p.position = *position)
        }
        Command::ScaleReferenceImage { scale } => place_reference_image(map, |p| p.scale = *scale),
        Command::SetReferenceImageOpacity { opacity } => {
            place_reference_image(map, |p| p.opacity = *opacity)
        }
        Command::RemoveReferenceImage => remove_reference_image(map),
        _ => unreachable!("compile passes only reference image Commands here"),
    }
}

/// Sets the reference image, replacing any other. Its bytes must be a PNG or JPEG whose header
/// can be read, and its placement must have no [`problem`](ReferencePlacement::problem).
fn set_reference_image(
    image: &Blob,
    placement: &ReferencePlacement,
) -> Result<Vec<Op>, CommandError> {
    if ImageHeader::read(image).is_none() {
        return Err(CommandError::InvalidReferenceImage);
    }
    check(placement)?;
    Ok(vec![Op::SetReferenceImage {
        image: Some(Box::new(ReferenceImage {
            image: image.clone(),
            placement: placement.clone(),
        })),
    }])
}

/// Changes the placement of the reference image with `edit`.
fn place_reference_image(
    map: &Map,
    edit: impl FnOnce(&mut ReferencePlacement),
) -> Result<Vec<Op>, CommandError> {
    let mut placement = map
        .reference_image()
        .ok_or(CommandError::NoReferenceImage)?
        .placement
        .clone();
    edit(&mut placement);
    check(&placement)?;
    Ok(vec![Op::SetReferencePlacement { placement }])
}

/// Removes the reference image.
fn remove_reference_image(map: &Map) -> Result<Vec<Op>, CommandError> {
    map.reference_image()
        .ok_or(CommandError::NoReferenceImage)?;
    Ok(vec![Op::SetReferenceImage { image: None }])
}

fn check(placement: &ReferencePlacement) -> Result<(), CommandError> {
    match placement.problem() {
        Some(problem) => Err(CommandError::InvalidReferencePlacement(problem)),
        None => Ok(()),
    }
}
