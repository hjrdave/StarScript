//! The Heightmap Importer: Landmasses traced from a grayscale or black-and-white image, like
//! Wonderdraft's (ADR 0037). The image is decoded once to a grid of brightness, at most
//! [`MAX_GRID`] samples along its longer side; tracing that grid with the settings is fast
//! enough for a preview to repeat as they change. Nothing raster is stored (ADR 0002).
//!
//! The outlines are traced as the Landmass Wizard's are (`contour.rs`): water enclosed by land
//! (below the sea level, inside a coast) is filled in, and land inside it dropped with it, so
//! every Landmass is one solid part and Lakes are for the user to add.
use std::io::Cursor;

use thiserror::Error;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::command::Command;
use crate::geometry::{MultiPolygon, Rect};
use crate::id::Id;

use super::contour::Grid;
use super::wizard_command;

/// The most samples along the grid's longer side: a larger image is averaged down to this, so
/// tracing it stays fast and its outlines a sensible size.
pub const MAX_GRID: usize = 512;

/// The most bytes an image may decode to (at one byte per channel), so a huge or hostile image
/// is refused before it is decoded.
const MAX_DECODED_BYTES: usize = 256 << 20;

/// The blur radius at full smoothing, in grid samples.
const MAX_SMOOTHING_SAMPLES: f64 = 4.0;

/// How far simplifying may move a coast, in grid samples.
const SIMPLIFY_SAMPLES: f64 = 0.35;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8] = &[0xFF, 0xD8, 0xFF];

/// Why an image can't be imported as a heightmap.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum HeightmapError {
    /// The bytes are not a PNG or a JPEG.
    #[error("the image is not a PNG or a JPEG")]
    Unsupported,
    /// The bytes start like a PNG or JPEG but can't be decoded.
    #[error("the image can't be decoded: {0}")]
    Corrupt(String),
    /// The image has no pixels, or too many to decode.
    #[error("the image is {width} by {height} pixels, which can't be imported")]
    Size {
        /// Its width in pixels.
        width: u64,
        /// Its height in pixels.
        height: u64,
    },
}

/// Which shade of the image is land.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HeightmapLand {
    /// Light is high ground and dark is sea, as in most heightmaps.
    #[default]
    Light,
    /// Dark is land and light is sea.
    Dark,
}

/// The Heightmap Importer's settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct HeightmapSettings {
    /// The sea level, from 0 to 1: land is where the image's height (its brightness, or its
    /// darkness for [`HeightmapLand::Dark`]) is above it. Raising it shrinks the land.
    pub sea_level: f64,
    /// Which shade is land.
    pub land: HeightmapLand,
    /// How much the image is blurred before tracing, from 0 (not at all) to 1, rounding off
    /// pixel steps and noise in the coast.
    pub smoothing: f64,
    /// The area of the Canvas the image is stretched to fill.
    pub area: Rect,
    /// Landmasses smaller than this, in square Canvas units, are dropped as specks. Anything
    /// under one grid sample is dropped whatever it is.
    pub min_area: f64,
}

/// A decoded heightmap: the image's brightness on a grid, from 0 (black) to 1 (white).
#[derive(Clone, PartialEq, Debug)]
pub struct Heightmap {
    width: usize,
    height: usize,
    values: Vec<f64>,
}

impl Heightmap {
    /// Decodes a PNG or JPEG to grayscale and averages it down to at most [`MAX_GRID`] samples
    /// along its longer side. Color is weighed as the eye sees it; transparency is ignored.
    pub fn decode(image: &[u8]) -> Result<Self, HeightmapError> {
        let luma = if image.starts_with(PNG_SIGNATURE) {
            decode_png(image)?
        } else if image.starts_with(JPEG_SIGNATURE) {
            decode_jpeg(image)?
        } else {
            return Err(HeightmapError::Unsupported);
        };
        Ok(Self::averaged(&luma))
    }

    /// The grid's size in samples, across and down.
    pub fn size(&self) -> [usize; 2] {
        [self.width, self.height]
    }

    /// The outlines of the land, one solid part each, inside `settings.area`. Empty for an
    /// empty area or no land. It does not touch the Map, so a preview can call it as often as
    /// the settings change.
    pub fn landmasses(&self, settings: &HeightmapSettings) -> Vec<MultiPolygon> {
        let Some(grid) = Grid::new(settings.area, [self.width, self.height]) else {
            return Vec::new();
        };
        let sea = unit(settings.sea_level, 0.5);
        let heights: Vec<f64> = match settings.land {
            HeightmapLand::Light => self.values.clone(),
            HeightmapLand::Dark => self.values.iter().map(|v| 1.0 - v).collect(),
        };
        let heights = self.smoothed(heights, settings.smoothing);
        let sample = grid.cell[0] * grid.cell[1];
        // `max` skips a NaN, so a missing minimum is one sample.
        let min_area = settings.min_area.max(sample);
        let tolerance = SIMPLIFY_SAMPLES * grid.cell[0].min(grid.cell[1]);
        grid.outlines(&heights, sea, min_area, tolerance)
    }

    /// `luma` with each block of pixels averaged to one sample.
    fn averaged(luma: &Luma) -> Self {
        let Luma {
            width,
            height,
            ref pixels,
        } = *luma;
        let step = width.max(height).div_ceil(MAX_GRID).max(1);
        let (grid_width, grid_height) = (width.div_ceil(step), height.div_ceil(step));
        let mut sums = vec![0u64; grid_width * grid_height];
        let mut counts = vec![0u64; grid_width * grid_height];
        for (y, row) in pixels.chunks_exact(width.max(1)).take(height).enumerate() {
            let line = (y / step) * grid_width;
            for (x, &value) in row.iter().enumerate() {
                sums[line + x / step] += u64::from(value);
                counts[line + x / step] += 1;
            }
        }
        let values = sums
            .iter()
            .zip(&counts)
            .map(|(&sum, &count)| sum as f64 / (count.max(1) as f64 * 255.0))
            .collect();
        Self {
            width: grid_width,
            height: grid_height,
            values,
        }
    }

    /// `heights` blurred by a box twice across and down, its radius from `smoothing`.
    fn smoothed(&self, mut heights: Vec<f64>, smoothing: f64) -> Vec<f64> {
        let radius = (unit(smoothing, 0.0) * MAX_SMOOTHING_SAMPLES).round() as usize;
        if radius == 0 {
            return heights;
        }
        for _ in 0..2 {
            heights = box_blur(&heights, self.width, self.height, radius, [1, self.width]);
            heights = box_blur(&heights, self.height, self.width, radius, [self.width, 1]);
        }
        heights
    }
}

/// `values` averaged over `radius` samples either way along lines `len` samples long, `count`
/// of them. `[step, stride]` are the index steps along a line and from one line to the next.
/// Samples past the ends repeat the end one.
fn box_blur(
    values: &[f64],
    len: usize,
    count: usize,
    radius: usize,
    [step, stride]: [usize; 2],
) -> Vec<f64> {
    let mut out = vec![0.0; values.len()];
    if len == 0 {
        return out;
    }
    let span = (2 * radius + 1) as f64;
    for line in 0..count {
        let sample = |k: isize| {
            let k = k.clamp(0, len as isize - 1) as usize;
            values[line * stride + k * step]
        };
        let r = radius as isize;
        let mut sum: f64 = (-r..=r).map(sample).sum();
        for k in 0..len {
            out[line * stride + k * step] = sum / span;
            let k = k as isize;
            sum += sample(k + r + 1) - sample(k - r);
        }
    }
    out
}

/// The Command that adds `outlines` to the Map as Landmasses on top of `parent` (the top level
/// when `None`), as one Undo step. `None` when there is nothing to add.
pub fn heightmap_command(
    outlines: &[MultiPolygon],
    parent: Option<Id>,
    new_id: impl FnMut() -> Id,
) -> Option<Command> {
    wizard_command(outlines, parent, new_id)
}

/// `value` clamped to 0 to 1, or `default` if it is not a number.
fn unit(value: f64, default: f64) -> f64 {
    if value.is_nan() {
        default
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// A decoded image's brightness, one byte per pixel, row by row.
struct Luma {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

/// A PNG's brightness.
fn decode_png(image: &[u8]) -> Result<Luma, HeightmapError> {
    let corrupt = |error: png::DecodingError| HeightmapError::Corrupt(error.to_string());
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(image),
        png::Limits {
            bytes: MAX_DECODED_BYTES,
        },
    );
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(corrupt)?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    let size = HeightmapError::Size {
        width: u64::from(width),
        height: u64::from(height),
    };
    let bytes = reader.output_buffer_size().ok_or(size.clone())?;
    if width == 0 || height == 0 || bytes > MAX_DECODED_BYTES {
        return Err(size);
    }
    let mut buffer = vec![0; bytes];
    let frame = reader.next_frame(&mut buffer).map_err(corrupt)?;
    let channels = frame.color_type.samples();
    let (width, height) = (frame.width as usize, frame.height as usize);
    let pixels = buffer
        .chunks_exact(frame.line_size)
        .take(height)
        .flat_map(|line| line.chunks_exact(channels).take(width))
        .map(|pixel| match pixel {
            [r, g, b, ..] => brightness(*r, *g, *b),
            [gray, ..] => *gray,
            [] => 0,
        })
        .collect();
    Ok(Luma {
        width,
        height,
        pixels,
    })
}

/// A JPEG's brightness.
fn decode_jpeg(image: &[u8]) -> Result<Luma, HeightmapError> {
    let corrupt =
        |error: zune_jpeg::errors::DecodeErrors| HeightmapError::Corrupt(error.to_string());
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::Luma)
        .set_max_width(usize::MAX)
        .set_max_height(usize::MAX);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(image), options);
    decoder.decode_headers().map_err(corrupt)?;
    let Some(info) = decoder.info() else {
        return Err(HeightmapError::Corrupt("no image header".into()));
    };
    let (width, height) = (usize::from(info.width), usize::from(info.height));
    // Decoding holds every component of each pixel before converting it to brightness.
    let components = usize::from(info.components).max(1);
    if width == 0 || height == 0 || width * height * components > MAX_DECODED_BYTES {
        return Err(HeightmapError::Size {
            width: width as u64,
            height: height as u64,
        });
    }
    let pixels = decoder.decode().map_err(corrupt)?;
    if pixels.len() < width * height {
        return Err(HeightmapError::Corrupt("fewer pixels than its size".into()));
    }
    Ok(Luma {
        width,
        height,
        pixels,
    })
}

/// The brightness of an sRGB color as the eye sees it (Rec. 601 weights), from 0 to 255.
fn brightness(r: u8, g: u8, b: u8) -> u8 {
    let sum = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b);
    u8::try_from((sum + 500) / 1000).unwrap_or(u8::MAX)
}
