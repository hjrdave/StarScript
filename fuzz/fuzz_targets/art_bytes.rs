//! Parses arbitrary bytes as Stamp art (PNG or SVG), as for art embedded in a Map file, and
//! rasterises it at a typical Stamp size.
#![no_main]

use libfuzzer_sys::fuzz_target;
use starscript_render::raster::Art;

fuzz_target!(|data: &[u8]| {
    if let Ok(art) = Art::from_bytes(data) {
        let _ = art.rasterise(256);
    }
});
