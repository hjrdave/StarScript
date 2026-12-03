//! Turning Asset art into pixels (ADR 0003): SVG through resvg at whatever width is needed,
//! PNG at its native resolution.

use std::path::{Path, PathBuf};

use resvg::{tiny_skia, usvg};
use starscript_core::asset::ArtFormat;

/// The longest side [`Art::rasterise`] produces, so a runaway zoom can't exhaust memory.
pub const MAX_RASTER_SIZE: u32 = 8192;

/// How far an SVG's drawn content may reach past its own edges, as a share of its longer side.
/// Real art stays within a thousandth of that. Content far outside, from huge coordinates or
/// stroke widths, makes tiny-skia's fixed-point rasteriser panic (#814); with this limit and
/// [`MAX_RASTER_SIZE`] no point is more than 16384 px from the image.
const MAX_SVG_OVERHANG: f32 = 1.0;

/// Premultiplied-alpha, sRGB-encoded RGBA8 pixels, rows top to bottom. Atlases store this.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Raster {
    /// A fully transparent raster.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        let channels = &self.pixels[i..i + 4];
        [channels[0], channels[1], channels[2], channels[3]]
    }

    /// The same pixels with straight alpha, as PNG files store them.
    pub fn unpremultiplied(&self) -> Vec<u8> {
        let mut pixels = self.pixels.clone();
        for px in pixels.chunks_exact_mut(4) {
            let alpha = u32::from(px[3]);
            if alpha > 0 && alpha < 255 {
                for channel in &mut px[..3] {
                    *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        pixels
    }
}

/// Decodes a PNG of at most `max_side` pixels on each side into RGBA. The limit is checked
/// against the header before any pixels are decoded, so a small file from a pack or a Map
/// can't ask for a huge image.
pub fn decode_png(data: &[u8], max_side: u32) -> Result<image::RgbaImage, image::ImageError> {
    if !palette_is_whole(data) {
        return Err(image::ImageError::Decoding(
            image::error::DecodingError::new(
                image::ImageFormat::Png.into(),
                "the palette's length is not a multiple of 3",
            ),
        ));
    }
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(data), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(max_side);
    limits.max_image_height = Some(max_side);
    reader.limits(limits);
    Ok(reader.decode()?.into_rgba8())
}

/// False if the PNG has a palette (`PLTE`) chunk whose length isn't a whole number of RGB
/// entries. The `png` crate (0.18.1) panics on such a palette instead of returning an error
/// (found by the `art_bytes` fuzz target, #809). Other damage is left to the decoder.
fn palette_is_whole(data: &[u8]) -> bool {
    let mut rest = data.get(8..).unwrap_or_default();
    while let Some((head, after)) = rest.split_first_chunk::<8>() {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        match &head[4..] {
            b"PLTE" => return len.is_multiple_of(3),
            b"IDAT" | b"IEND" => return true,
            _ => {}
        }
        // The chunk's data and its 4-byte CRC.
        rest = after.get(len.saturating_add(4)..).unwrap_or_default();
    }
    true
}

/// True if everything `tree` draws, strokes included, lies within [`MAX_SVG_OVERHANG`] of its
/// size past each edge. An SVG that draws nothing has no bounding box, and passes.
fn within_bounds(tree: &usvg::Tree) -> bool {
    let size = tree.size();
    let reach = size.width().max(size.height()) * MAX_SVG_OVERHANG;
    let Some(drawn) = tree.root().abs_stroke_bounding_box() else {
        return true;
    };
    let edges = [drawn.left(), drawn.top(), drawn.right(), drawn.bottom()];
    edges.iter().all(|edge| edge.is_finite())
        && drawn.left() >= -reach
        && drawn.top() >= -reach
        && drawn.right() <= size.width() + reach
        && drawn.bottom() <= size.height() + reach
}

/// Asset art that could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    #[error("is not a valid SVG: {0}")]
    Svg(#[from] usvg::Error),
    #[error("is not a valid PNG: {0}")]
    Png(#[from] image::ImageError),
    #[error("{}: cannot be read", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// An SVG whose content reaches far outside its own size (see [`MAX_SVG_OVERHANG`]).
    #[error("is not a usable SVG: it draws far outside its own size")]
    SvgOutOfBounds,
    #[error("{}: is neither an .svg nor a .png file", path.display())]
    UnknownFormat { path: PathBuf },
    /// Art read from a file that then failed to parse.
    #[error("{}: cannot be loaded", path.display())]
    File {
        path: PathBuf,
        #[source]
        source: Box<ArtError>,
    },
}

/// One Asset's art (or Silhouette), parsed and ready to rasterise.
pub enum Art {
    Svg(Box<usvg::Tree>),
    Png(Raster),
}

impl Art {
    /// Loads an `.svg` or `.png` file.
    pub fn load(path: &Path) -> Result<Self, ArtError> {
        let format = ArtFormat::from_path(path).ok_or_else(|| ArtError::UnknownFormat {
            path: path.to_path_buf(),
        })?;
        let data = std::fs::read(path).map_err(|source| ArtError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        match format {
            ArtFormat::Svg => Self::from_svg(&data),
            ArtFormat::Png => Self::from_png(&data),
        }
        .map_err(|source| ArtError::File {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }

    /// Parses art held in memory, such as an embedded copy, telling a PNG from an SVG by its
    /// signature.
    pub fn from_bytes(data: &[u8]) -> Result<Self, ArtError> {
        if data.starts_with(b"\x89PNG") {
            Self::from_png(data)
        } else {
            Self::from_svg(data)
        }
    }

    /// Parses an SVG. An `<image>` that names a file is dropped, so art from a pack or a Map
    /// file can't make the app read other files; images held in the SVG as `data:` URLs load.
    pub fn from_svg(data: &[u8]) -> Result<Self, ArtError> {
        let options = usvg::Options {
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
                resolve_string: Box::new(|_, _| None),
            },
            ..usvg::Options::default()
        };
        let tree = usvg::Tree::from_data(data, &options)?;
        if !within_bounds(&tree) {
            return Err(ArtError::SvgOutOfBounds);
        }
        Ok(Art::Svg(Box::new(tree)))
    }

    /// Parses a PNG of at most [`MAX_RASTER_SIZE`] pixels a side, the most an SVG rasterises
    /// to.
    pub fn from_png(data: &[u8]) -> Result<Self, ArtError> {
        let image = decode_png(data, MAX_RASTER_SIZE)?;
        let (width, height) = image.dimensions();
        let mut pixels = image.into_raw();
        for px in pixels.chunks_exact_mut(4) {
            let alpha = u16::from(px[3]);
            for channel in &mut px[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        Ok(Art::Png(Raster {
            width,
            height,
            pixels,
        }))
    }

    pub fn format(&self) -> ArtFormat {
        match self {
            Art::Svg(_) => ArtFormat::Svg,
            Art::Png(_) => ArtFormat::Png,
        }
    }

    /// The art's own size: an SVG's width and height, or a PNG's pixels.
    pub fn size(&self) -> [f32; 2] {
        match self {
            Art::Svg(tree) => [tree.size().width(), tree.size().height()],
            Art::Png(raster) => [raster.width as f32, raster.height as f32],
        }
    }

    /// Rasterises an SVG `width` pixels wide, with the height following its aspect ratio,
    /// both capped at [`MAX_RASTER_SIZE`]. A PNG ignores `width` and keeps its own pixels.
    pub fn rasterise(&self, width: u32) -> Raster {
        let tree = match self {
            Art::Png(raster) => return raster.clone(),
            Art::Svg(tree) => tree,
        };
        let [art_width, art_height] = self.size();
        let mut width = width.clamp(1, MAX_RASTER_SIZE);
        let mut height = ((width as f32 * art_height / art_width).round() as u32).max(1);
        if height > MAX_RASTER_SIZE {
            width = ((width as f32 * MAX_RASTER_SIZE as f32 / height as f32).round() as u32).max(1);
            height = MAX_RASTER_SIZE;
        }
        let Some(mut pixmap) = tiny_skia::Pixmap::new(width, height) else {
            // Both sides are at least 1 and at most MAX_RASTER_SIZE, so this does not happen.
            return Raster {
                width,
                height,
                pixels: vec![0; (width * height * 4) as usize],
            };
        };
        let transform =
            tiny_skia::Transform::from_scale(width as f32 / art_width, height as f32 / art_height);
        resvg::render(tree, transform, &mut pixmap.as_mut());
        Raster {
            width,
            height,
            pixels: pixmap.take(),
        }
    }

    /// Rasterises so the longer side is `size` pixels. A PNG keeps its own pixels.
    pub fn rasterise_fit(&self, size: u32) -> Raster {
        let [width, height] = self.size();
        let scale = size as f32 / width.max(height);
        self.rasterise((width * scale).round() as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// A 1x1 palette PNG whose `PLTE` chunk holds `palette`, with correct CRCs.
    fn palette_png(palette: &[u8]) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = png.len();
            png.extend_from_slice(kind);
            png.extend_from_slice(data);
            let crc = crc32(&png[start..]);
            png.extend_from_slice(&crc.to_be_bytes());
        };
        // 1x1, 8-bit, colour type 3 (palette).
        chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 3, 0, 0, 0]);
        chunk(b"PLTE", palette);
        // zlib stream of one row: filter byte 0, palette index 0.
        chunk(
            b"IDAT",
            &[0x78, 0x9c, 0x63, 0x60, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01],
        );
        chunk(b"IEND", &[]);
        png
    }

    /// Inputs from the `art_bytes` fuzz target (#814): the first two made tiny-skia panic in
    /// release builds too, the third tripped a debug assertion.
    const FAR_OUTSIDE: [&str; 3] = [
        r##"<svg xmlnu="http://www.w3`.org/2000/svg" viewBox="1 0 16 16" width="16" height="16" fill="httnone" stroke="#Fff" stroke-width="8.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2 2h9v5H73-333333333v4H2ZHM9 9h5v5H9Z"/></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="5ound" stroke-linejoin="rd"><path d="M30 1h7v4h5v8H7-111111111111111111111111111111v5H2Z"/></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" tiewBox="0 0 hAMA16 16" width="16" height="16" fill="~one" stroke="#fff" stroke-width="00000000000000000000000000000000000686704751.5" stroke-linecap="round" strokd-linejoin="round"><path d="M8 3v10M3 8h10"/></svg>"##,
    ];

    #[test]
    fn an_svg_drawing_far_outside_its_size_is_an_error_not_a_panic() {
        for svg in FAR_OUTSIDE {
            assert!(
                matches!(
                    Art::from_bytes(svg.as_bytes()),
                    Err(ArtError::SvgOutOfBounds)
                ),
                "{svg}"
            );
        }
    }

    #[test]
    fn an_svg_that_draws_nothing_loads() {
        let empty = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"/>"#;
        let art = Art::from_svg(empty.as_bytes()).unwrap();
        assert_eq!(art.rasterise(20).pixels, vec![0; 20 * 10 * 4]);
    }

    #[test]
    fn content_a_little_outside_its_size_still_loads() {
        // A stroke on the edge and a shape one width past it: within the limit.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <rect x="0" y="0" width="20" height="10" fill="none" stroke="black" stroke-width="4"/>
            <rect x="-20" y="0" width="5" height="5"/>
        </svg>"#;
        let art = Art::from_svg(svg.as_bytes()).unwrap();
        assert_eq!(art.rasterise(40).width, 40);
        let beyond = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <rect x="-45" y="0" width="5" height="5"/>
        </svg>"#;
        assert!(matches!(
            Art::from_svg(beyond.as_bytes()),
            Err(ArtError::SvgOutOfBounds)
        ));
    }

    #[test]
    fn every_bundled_svg_is_within_bounds() {
        let mut stack = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")];
        let mut checked = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "svg") {
                    let data = std::fs::read(&path).unwrap();
                    Art::from_svg(&data).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "no SVGs found under assets/");
    }

    #[test]
    fn a_palette_png_decodes() {
        let image = decode_png(&palette_png(&[255, 0, 0]), MAX_RASTER_SIZE).unwrap();
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }

    #[test]
    fn a_palette_of_part_entries_is_an_error_not_a_panic() {
        let damaged = palette_png(&[255, 0, 0, 7]);
        assert!(decode_png(&damaged, MAX_RASTER_SIZE).is_err());
        assert!(matches!(Art::from_bytes(&damaged), Err(ArtError::Png(_))));
    }

    const RING: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
        <rect x="1" y="1" width="18" height="8" fill="none" stroke="black" stroke-width="2"/>
    </svg>"#;

    #[test]
    fn svgs_rasterise_at_the_requested_width() {
        let art = Art::from_svg(RING.as_bytes()).unwrap();
        assert_eq!(art.size(), [20.0, 10.0]);
        let raster = art.rasterise(200);
        assert_eq!([raster.width, raster.height], [200, 100]);
        assert_eq!(raster.pixel(5, 50), [0, 0, 0, 255], "the stroke is ink");
        assert_eq!(raster.pixel(100, 50), [0, 0, 0, 0], "the inside is empty");
        let fitted = art.rasterise_fit(40);
        assert_eq!([fitted.width, fitted.height], [40, 20]);
    }

    #[test]
    fn an_image_naming_a_file_is_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside.svg");
        let red = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/></svg>"#;
        std::fs::write(&outside, red).unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10">
                <image width="10" height="10" xlink:href="{}"/>
            </svg>"#,
            outside.display()
        );
        let raster = Art::from_svg(svg.as_bytes()).unwrap().rasterise(10);
        assert_eq!(raster.pixel(5, 5), [0, 0, 0, 0], "the file was not read");
    }

    #[test]
    fn an_image_held_in_the_svg_still_loads() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <image width="10" height="10" href="data:image/svg+xml;utf8,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' height='10'%3E%3Crect width='10' height='10' fill='red'/%3E%3C/svg%3E"/>
        </svg>"#;
        let raster = Art::from_svg(svg.as_bytes()).unwrap().rasterise(10);
        assert_eq!(raster.pixel(5, 5), [255, 0, 0, 255]);
    }

    #[test]
    fn huge_rasters_are_capped() {
        let art = Art::from_svg(RING.as_bytes()).unwrap();
        let raster = art.rasterise(u32::MAX);
        assert_eq!(
            [raster.width, raster.height],
            [MAX_RASTER_SIZE, MAX_RASTER_SIZE / 2]
        );
    }

    #[test]
    fn pngs_keep_their_pixels_and_are_premultiplied() {
        let mut png = Vec::new();
        image::write_buffer_with_format(
            &mut std::io::Cursor::new(&mut png),
            &[200, 100, 50, 128, 10, 20, 30, 255],
            2,
            1,
            image::ExtendedColorType::Rgba8,
            image::ImageFormat::Png,
        )
        .unwrap();
        let art = Art::from_png(&png).unwrap();
        let raster = art.rasterise(1000);
        assert_eq!([raster.width, raster.height], [2, 1]);
        assert_eq!(raster.pixel(0, 0), [100, 50, 25, 128]);
        assert_eq!(raster.pixel(1, 0), [10, 20, 30, 255]);
        assert_eq!(&raster.unpremultiplied()[..4], &[199, 100, 50, 128]);
    }

    /// A 1×1 PNG whose header claims `width` × `height`, with the header's checksum fixed up.
    fn png_claiming(width: u32, height: u32) -> Vec<u8> {
        let mut png = Vec::new();
        image::write_buffer_with_format(
            &mut std::io::Cursor::new(&mut png),
            &[0, 0, 0, 255],
            1,
            1,
            image::ExtendedColorType::Rgba8,
            image::ImageFormat::Png,
        )
        .unwrap();
        // The IHDR chunk: length at 8, type at 12, width at 16, height at 20, CRC at 29.
        png[16..20].copy_from_slice(&width.to_be_bytes());
        png[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = png[12..29].iter().fold(!0u32, |mut crc, &byte| {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
            crc
        });
        png[29..33].copy_from_slice(&(!crc).to_be_bytes());
        png
    }

    #[test]
    fn a_png_claiming_a_huge_size_is_refused_before_decoding() {
        for (width, height) in [
            (MAX_RASTER_SIZE + 1, 1),
            (1, MAX_RASTER_SIZE + 1),
            (100_000, 100_000),
        ] {
            let png = png_claiming(width, height);
            let error = Art::from_png(&png).err().unwrap();
            assert!(
                matches!(&error, ArtError::Png(image::ImageError::Limits(_))),
                "{width} by {height}: {error}"
            );
            assert!(matches!(
                decode_png(&png, MAX_RASTER_SIZE),
                Err(image::ImageError::Limits(_))
            ));
        }
        // A side equal to the limit is allowed.
        assert!(decode_png(&png_claiming(1, 1), 1).is_ok());
    }

    #[test]
    fn bad_files_name_themselves() {
        let error = Art::load(Path::new("nowhere/ghost.svg")).err().unwrap();
        assert!(
            error
                .to_string()
                .starts_with("nowhere/ghost.svg: cannot be read")
        );
        assert!(Art::from_svg(b"<not svg").is_err());
    }

    #[test]
    fn errors_keep_the_underlying_cause() {
        use std::error::Error;
        let svg = Art::from_svg(b"<not svg").err().unwrap();
        assert!(matches!(svg, ArtError::Svg(_)));
        assert!(svg.source().is_some());
        let png = Art::from_png(b"not a png").err().unwrap();
        assert!(matches!(png, ArtError::Png(_)));
        assert!(png.source().is_some());
        let io = Art::load(Path::new("nowhere/ghost.png")).err().unwrap();
        assert!(matches!(io, ArtError::Io { .. }));
        assert!(io.source().is_some());

        let dir = std::env::temp_dir().join(format!("starscript-art-error-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.svg");
        std::fs::write(&bad, b"<not svg").unwrap();
        let file = Art::load(&bad).err().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(file, ArtError::File { .. }));
        assert!(file.source().is_some());
        assert!(file.to_string().starts_with(&*bad.display().to_string()));

        let unknown = Art::load(Path::new("art.xyz")).err().unwrap();
        assert!(matches!(unknown, ArtError::UnknownFormat { .. }));
    }
}
