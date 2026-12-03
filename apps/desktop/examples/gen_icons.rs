//! Renders `packaging/StarScript_AppIcon.svg` (the logo on a rounded-square tile) into the icon
//! set: square PNGs and a multi-size `icon.ico`. Run from the repo root:
//!
//! `cargo run -p starscript-desktop --example gen_icons -- apps/desktop/packaging/icons`

#![allow(clippy::unwrap_used, clippy::expect_used)]

use starscript_render::raster::Art;

/// The tile rasterised to `side` pixels square, unpremultiplied. The 100 px margin of Apple's
/// icon grid is already in the art, so nothing is padded here.
fn square(side: u32) -> Vec<u8> {
    let art = Art::from_svg(include_bytes!("../packaging/StarScript_AppIcon.svg")).unwrap();
    let r = art.rasterise(side);
    assert_eq!((r.width, r.height), (side, side));
    r.unpremultiplied()
}

fn png(side: u32) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(
        &mut buf,
        &square(side),
        side,
        side,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .unwrap();
    buf.into_inner()
}

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    for s in [32, 128, 256, 512] {
        std::fs::write(format!("{dir}/{s}x{s}.png"), png(s)).unwrap();
    }
    // cargo-packager only maps a 1024 px PNG to a macOS icon type when it is named @2x.
    std::fs::write(format!("{dir}/512x512@2x.png"), png(1024)).unwrap();
    let sizes = [16u32, 32, 48, 64, 128, 256];
    let imgs: Vec<_> = sizes.iter().map(|&s| png(s)).collect();
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, d) in sizes.iter().zip(&imgs) {
        let b = if *s >= 256 { 0 } else { *s as u8 };
        ico.extend([b, b, 0, 0, 1, 0, 32, 0]);
        ico.extend((d.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += d.len() as u32;
    }
    for d in imgs {
        ico.extend(d);
    }
    std::fs::write(format!("{dir}/icon.ico"), ico).unwrap();
}
