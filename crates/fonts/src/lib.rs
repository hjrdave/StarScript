//! The fonts bundled with the app (ADR 0006), embedded so a Map renders the same everywhere.
//!
//! The files live in `assets/fonts/`, one folder per family with its `OFL.txt`. They are a
//! crate of their own so `cargo deny` checks their license.

/// One bundled font file.
#[derive(Clone, Copy, Debug)]
pub struct BundledFont {
    /// The family name as Labels store it, such as "Cinzel".
    pub family: &'static str,
    /// The file name under `assets/fonts/<folder>/`.
    pub file: &'static str,
    pub data: &'static [u8],
}

/// One bundled family and its license.
#[derive(Clone, Copy, Debug)]
pub struct BundledFamily {
    pub name: &'static str,
    /// The folder under `assets/fonts/`.
    pub folder: &'static str,
    /// The full text of its SIL Open Font License, with the copyright notice.
    pub license: &'static str,
    /// Whether it supplies characters the display families lack, rather than being offered
    /// for Labels in its own right.
    pub fallback: bool,
}

/// The family used for characters a Label's own family lacks.
pub const FALLBACK_FAMILY: &str = "Noto Serif";

macro_rules! fonts {
    ($($family:literal in $folder:literal: [$($file:literal),+ $(,)?]),+ $(,)?) => {
        /// Every bundled font file.
        pub const FONTS: &[BundledFont] = &[$($(BundledFont {
            family: $family,
            file: $file,
            data: include_bytes!(concat!("../../../assets/fonts/", $folder, "/", $file)),
        },)+)+];

        /// Every bundled family, display families first in menu order, then the fallback.
        pub const FAMILIES: &[BundledFamily] = &[$(BundledFamily {
            name: $family,
            folder: $folder,
            license: include_str!(concat!("../../../assets/fonts/", $folder, "/OFL.txt")),
            fallback: matches!($family.as_bytes(), b"Noto Serif"),
        },)+];
    };
}

fonts! {
    "Cinzel" in "cinzel": ["Cinzel[wght].ttf"],
    "IM Fell Double Pica" in "imfelldoublepica": [
        "IMFELLDoublePica-Regular.ttf",
        "IMFELLDoublePica-Italic.ttf",
    ],
    "Almendra" in "almendra": [
        "Almendra-Regular.ttf",
        "Almendra-Italic.ttf",
        "Almendra-Bold.ttf",
        "Almendra-BoldItalic.ttf",
    ],
    "Uncial Antiqua" in "uncialantiqua": ["UncialAntiqua-Regular.ttf"],
    "MedievalSharp" in "medievalsharp": ["MedievalSharp.ttf"],
    "Noto Serif" in "notoserif": ["NotoSerif[wdth,wght].ttf", "NotoSerif-Italic[wdth,wght].ttf"],
}

/// The family of the UI's proportional font.
pub const UI_PROPORTIONAL_FAMILY: &str = "Inter";
/// The family of the UI's monospace font.
pub const UI_MONOSPACE_FAMILY: &str = "JetBrains Mono";

/// The fonts the UI itself uses. Kept apart from [`FONTS`] and [`FAMILIES`] so the Label font
/// list, the Label font database and the fonts a Map embeds stay as ADR 0006 has them.
pub const UI_FONTS: &[BundledFont] = &[
    BundledFont {
        family: UI_PROPORTIONAL_FAMILY,
        file: "static/Inter_18pt-Regular.ttf",
        data: include_bytes!("../../../assets/fonts/Inter/static/Inter_18pt-Regular.ttf"),
    },
    BundledFont {
        family: UI_MONOSPACE_FAMILY,
        file: "static/JetBrainsMono-Regular.ttf",
        data: include_bytes!(
            "../../../assets/fonts/JetBrains_Mono/static/JetBrainsMono-Regular.ttf"
        ),
    },
];

/// Inter Medium, for UI text a little bolder than the rest. Not in [`UI_FONTS`], which holds one
/// regular face per family.
pub const UI_MEDIUM_FONT: BundledFont = BundledFont {
    family: UI_PROPORTIONAL_FAMILY,
    file: "static/Inter_18pt-Medium.ttf",
    data: include_bytes!("../../../assets/fonts/Inter/static/Inter_18pt-Medium.ttf"),
};

/// The UI font families and their licenses.
pub const UI_FAMILIES: &[BundledFamily] = &[
    BundledFamily {
        name: UI_PROPORTIONAL_FAMILY,
        folder: "Inter",
        license: include_str!("../../../assets/fonts/Inter/OFL.txt"),
        fallback: false,
    },
    BundledFamily {
        name: UI_MONOSPACE_FAMILY,
        folder: "JetBrains_Mono",
        license: include_str!("../../../assets/fonts/JetBrains_Mono/OFL.txt"),
        fallback: false,
    },
];

/// The families offered for Labels, in menu order.
pub const LABEL_FAMILIES: &[&str] = &[
    "Cinzel",
    "IM Fell Double Pica",
    "Almendra",
    "Uncial Antiqua",
    "MedievalSharp",
];

/// A short description of a Label family's lettering, for the font picker ("Capitals").
/// `None` for a family that is not in [`LABEL_FAMILIES`].
pub fn kind(family: &str) -> Option<&'static str> {
    Some(match family {
        "Cinzel" => "Capitals",
        "IM Fell Double Pica" => "Old-style serif",
        "Almendra" => "Calligraphic",
        "Uncial Antiqua" => "Uncial",
        "MedievalSharp" => "Medieval",
        _ => return None,
    })
}

/// Which weights and styles a family's bundled files give, worked out from the files so it
/// can't drift: "Weights 400–900" for a variable weight axis (its real range), else the faces
/// the separate files name, such as "Regular, Bold, Italic". Tells the user whether Weight and
/// Italic do anything. `None` for a family with no bundled files.
pub fn faces(family: &str) -> Option<String> {
    let files: Vec<&BundledFont> = FONTS.iter().filter(|f| f.family == family).collect();
    if files.is_empty() {
        return None;
    }
    if let Some((min, max)) = files.iter().find_map(|f| weight_axis(f.data)) {
        return Some(if min == max {
            format!("Weight {min}")
        } else {
            format!("Weights {min}–{max}")
        });
    }
    let mut names: Vec<&str> = files.iter().map(|f| face_name(f.file)).collect();
    names.sort_by_key(|name| FACE_ORDER.iter().position(|n| n == name));
    names.dedup();
    Some(names.join(", "))
}

/// The faces in the order [`faces`] lists them.
const FACE_ORDER: [&str; 4] = ["Regular", "Bold", "Italic", "Bold Italic"];

/// The face a static font file holds, from its name: "Almendra-BoldItalic.ttf" is
/// "Bold Italic", and a file with no style after the family ("MedievalSharp.ttf") is "Regular".
fn face_name(file: &str) -> &'static str {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    match stem.rsplit_once('-').map(|(_, style)| style) {
        Some("Bold") => "Bold",
        Some("Italic") => "Italic",
        Some("BoldItalic") => "Bold Italic",
        _ => "Regular",
    }
}

/// The range of the `wght` axis of a variable font's `fvar` table, rounded to whole weights.
/// `None` for a static font, or data that isn't a well-formed font.
fn weight_axis(data: &[u8]) -> Option<(u16, u16)> {
    let u16_at = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let tables = usize::from(u16_at(4)?);
    let fvar = (0..tables).find_map(|i| {
        let record = 12 + i * 16;
        (data.get(record..record + 4)? == b"fvar").then(|| u32_at(record + 8))?
    })? as usize;
    let axes = fvar + usize::from(u16_at(fvar + 4)?);
    let count = usize::from(u16_at(fvar + 8)?);
    let size = usize::from(u16_at(fvar + 10)?);
    (0..count).find_map(|i| {
        let axis = axes + i * size;
        if data.get(axis..axis + 4)? != b"wght" {
            return None;
        }
        // Fixed 16.16 values: min, default, max.
        let fixed = |at: usize| u32_at(at).map(|v| (f64::from(v as i32) / 65536.0).round() as u16);
        Some((fixed(axis + 4)?, fixed(axis + 12)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_family_has_fonts_and_an_ofl_license() {
        for family in FAMILIES {
            assert!(
                FONTS.iter().any(|font| font.family == family.name),
                "{} has no font files",
                family.name
            );
            assert!(
                family
                    .license
                    .contains("licensed under the SIL Open Font License, Version 1.1"),
                "{} is not under the OFL 1.1",
                family.name
            );
        }
        let (fallback, display): (Vec<&BundledFamily>, Vec<_>) =
            FAMILIES.iter().partition(|f| f.fallback);
        assert_eq!(
            fallback.iter().map(|f| f.name).collect::<Vec<_>>(),
            [FALLBACK_FAMILY]
        );
        assert_eq!(
            display.iter().map(|f| f.name).collect::<Vec<_>>(),
            LABEL_FAMILIES
        );
    }

    #[test]
    fn ui_fonts_are_not_label_fonts() {
        for family in UI_FAMILIES {
            assert!(!LABEL_FAMILIES.contains(&family.name));
            assert!(!FAMILIES.iter().any(|f| f.name == family.name));
            assert!(!FONTS.iter().any(|f| f.family == family.name));
            assert!(
                family
                    .license
                    .contains("licensed under the SIL Open Font License, Version 1.1")
            );
            assert!(UI_FONTS.iter().any(|f| f.family == family.name));
        }
    }

    #[test]
    fn font_files_are_truetype() {
        for font in FONTS.iter().chain(UI_FONTS).chain([&UI_MEDIUM_FONT]) {
            assert_eq!(
                &font.data[..4],
                b"\0\x01\0\0",
                "{} is not a TrueType font",
                font.file
            );
        }
    }

    #[test]
    fn every_label_family_has_a_kind() {
        for family in LABEL_FAMILIES {
            assert!(kind(family).is_some(), "{family}");
        }
        assert_eq!(kind("Cinzel"), Some("Capitals"));
        assert_eq!(kind(FALLBACK_FAMILY), None);
    }

    #[test]
    fn faces_come_from_the_bundled_files() {
        assert_eq!(faces("Cinzel").as_deref(), Some("Weights 400–900"));
        assert_eq!(
            faces("Almendra").as_deref(),
            Some("Regular, Bold, Italic, Bold Italic")
        );
        assert_eq!(
            faces("IM Fell Double Pica").as_deref(),
            Some("Regular, Italic")
        );
        assert_eq!(faces("MedievalSharp").as_deref(), Some("Regular"));
        assert_eq!(faces("Uncial Antiqua").as_deref(), Some("Regular"));
        assert_eq!(faces("Nope"), None);
    }

    #[test]
    fn a_static_font_has_no_weight_axis() {
        let almendra = FONTS.iter().find(|f| f.family == "Almendra").unwrap();
        assert_eq!(weight_axis(almendra.data), None);
        assert_eq!(weight_axis(b"short"), None);
    }
}
