//! Helpers shared by the render integration tests.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::Color;
use starscript_render::{Headless, RgbaImage};

/// A GPU adapter, software first, or `None` when there is none and the test should skip.
pub(crate) fn gpu() -> Option<Headless> {
    Headless::new(true).or_else(|_| Headless::new(false)).ok()
}

/// The RGBA bytes of the pixel at `x`, `y`.
pub(crate) fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

/// Whether `actual` is the opaque `expected` color, within 2 per channel.
pub(crate) fn is(actual: [u8; 4], expected: Color) -> bool {
    let expected = [expected.r, expected.g, expected.b, 0xff];
    actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 2)
}
