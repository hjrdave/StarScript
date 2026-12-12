//! The reference image: a picture under the Map, for tracing an existing map (ADR 0030).
//!
//! It is Map-level state, like the background, not an Object. Core keeps its encoded bytes
//! (PNG or JPEG) and never decodes them: it reads only the header, for the pixel size.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::embedded::Blob;
use crate::extra::Extra;
use crate::geometry::{Point, Rect};

/// A picture the user traces over. It is never exported.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReferenceImage {
    /// The encoded bytes of the picture, a PNG or a JPEG.
    pub image: Blob,
    /// Where it sits, its size and how strongly it shows.
    #[serde(flatten)]
    pub placement: ReferencePlacement,
}

impl ReferenceImage {
    /// The format and pixel size from the image's header, or `None` if it is not a PNG or
    /// JPEG whose header can be read.
    pub fn header(&self) -> Option<ImageHeader> {
        ImageHeader::read(&self.image)
    }

    /// The area it covers, in workspace units, or `None` if its header can't be read.
    pub fn rect(&self) -> Option<Rect> {
        let header = self.header()?;
        let [x, y] = self.placement.position;
        let scale = self.placement.scale;
        Some(Rect {
            min: [x, y],
            max: [
                x + f64::from(header.width) * scale,
                y + f64::from(header.height) * scale,
            ],
        })
    }
}

/// Where the reference image sits, its size and how strongly it shows. Fields left out take
/// their defaults.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ReferencePlacement {
    /// Where its top-left corner sits, in workspace units.
    pub position: Point,
    /// Canvas units per image pixel: 1 shows the image at its pixel size.
    pub scale: f64,
    /// How strongly it shows, from 0 (hidden) to 1 (opaque).
    pub opacity: f32,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for ReferencePlacement {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0],
            scale: 1.0,
            opacity: 0.5,
            extra: Extra::new(),
        }
    }
}

impl ReferencePlacement {
    /// Why these settings cannot be used, if they cannot.
    pub fn problem(&self) -> Option<String> {
        let [x, y] = self.position;
        if !(x.is_finite() && y.is_finite()) {
            return Some(format!("the position must be finite, not [{x}, {y}]"));
        }
        if !(self.scale.is_finite() && self.scale > 0.0) {
            return Some(format!("the scale must be above 0, not {}", self.scale));
        }
        if !(self.opacity.is_finite() && (0.0..=1.0).contains(&self.opacity)) {
            return Some(format!(
                "the opacity must be from 0 to 1, not {}",
                self.opacity
            ));
        }
        None
    }
}

/// The encodings a reference image can have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReferenceImageFormat {
    /// A PNG file.
    Png,
    /// A JPEG file.
    Jpeg,
}

/// What an image's header says: its format and pixel size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageHeader {
    /// How the image is encoded.
    pub format: ReferenceImageFormat,
    /// Its width in pixels, never 0.
    pub width: u32,
    /// Its height in pixels, never 0.
    pub height: u32,
}

impl ImageHeader {
    /// Reads the header of a PNG or JPEG without decoding the image. `None` if `bytes` are
    /// neither, the header is cut short, or it claims no pixels.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let header = png_header(bytes).or_else(|| jpeg_header(bytes))?;
        (header.width > 0 && header.height > 0).then_some(header)
    }
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// A PNG starts with its signature, then the IHDR chunk: a length, `IHDR`, the width and the
/// height as big-endian `u32`s.
fn png_header(bytes: &[u8]) -> Option<ImageHeader> {
    if bytes.get(..8)? != PNG_SIGNATURE || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    Some(ImageHeader {
        format: ReferenceImageFormat::Png,
        width: be_u32(bytes.get(16..20)?),
        height: be_u32(bytes.get(20..24)?),
    })
}

/// A JPEG is a run of segments after the SOI marker. The first start-of-frame segment
/// (SOF0 to SOF15, except DHT, JPG and DAC) holds the height and width as big-endian `u16`s.
fn jpeg_header(bytes: &[u8]) -> Option<ImageHeader> {
    if bytes.get(..2)? != [0xff, 0xd8] {
        return None;
    }
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            // Fill bytes before a marker.
            0xff => at += 1,
            // Markers without a length.
            0x01 | 0xd0..=0xd7 => at += 2,
            // The image data starts, or the image ends, before any frame header.
            0xd9 | 0xda => return None,
            _ => {
                let len = usize::from(be_u16(bytes.get(at + 2..at + 4)?));
                if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
                    return Some(ImageHeader {
                        format: ReferenceImageFormat::Jpeg,
                        height: u32::from(be_u16(bytes.get(at + 5..at + 7)?)),
                        width: u32::from(be_u16(bytes.get(at + 7..at + 9)?)),
                    });
                }
                if len < 2 {
                    return None;
                }
                at += 2 + len;
            }
        }
    }
}

fn be_u32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |n, &b| (n << 8) | u32::from(b))
}

fn be_u16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |n, &b| (n << 8) | u16::from(b))
}
