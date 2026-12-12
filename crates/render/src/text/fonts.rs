use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use cosmic_text::skrifa::prelude::*;
use cosmic_text::{Fallback, Family, FontSystem, Style, Weight, fontdb};
use starscript_core::{ContentHash, Embedded, FontFace};
use starscript_fonts::{FALLBACK_FAMILY, FONTS};

/// The bundled fonts, loaded once and shared by every Label.
pub struct Fonts {
    pub(super) system: FontSystem,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts")
            .field("faces", &self.system.db().len())
            .finish()
    }
}

/// Falls back to Noto Serif only: never to another display family, and never to system fonts.
struct BundledFallback {
    /// The display families as the fonts spell them, which can differ in case from
    /// [`LABEL_FAMILIES`](starscript_fonts::LABEL_FAMILIES) ("IM FELL Double Pica").
    display: &'static [&'static str],
}

impl Fallback for BundledFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &[FALLBACK_FAMILY]
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        self.display
    }

    fn script_fallback(&self, _script: unicode_script::Script, _locale: &str) -> &[&'static str] {
        &[]
    }
}

/// The largest embedded font file loaded. The bundled fonts are under 3 MB each; a Map from
/// someone else could embed a much bigger file for the font parser to read.
pub const MAX_EMBEDDED_FONT_BYTES: usize = 32 * 1024 * 1024;

impl Fonts {
    /// Loads every bundled font. This parses each font file, so do it once.
    pub fn bundled() -> Self {
        Self::from_sources(
            FONTS
                .iter()
                .map(|font| fontdb::Source::Binary(Arc::new(font.data))),
        )
    }

    /// The fonts a Map renders with: every font file it embeds, and the bundled files it
    /// doesn't. An embedded file wins over the bundled file of the same name (ADR 0005). An
    /// embedded file over [`MAX_EMBEDDED_FONT_BYTES`] is skipped, and the bundled file of its
    /// name is used.
    pub fn with_embedded(embedded: &Embedded) -> Self {
        let own: HashMap<&str, &[u8]> = embedded
            .fonts
            .iter()
            .filter_map(|(file, font)| Some((file.as_str(), &**embedded.blob(&font.data)?)))
            .filter(|(_, data)| data.len() <= MAX_EMBEDDED_FONT_BYTES)
            .collect();
        let bundled = FONTS
            .iter()
            .filter(|font| !own.contains_key(font.file))
            .map(|font| fontdb::Source::Binary(Arc::new(font.data)));
        let own = own
            .values()
            .map(|data| fontdb::Source::Binary(Arc::new(data.to_vec())));
        Self::from_sources(bundled.chain(own))
    }

    /// The embedded font files that differ from the bundled ones, by file name. Equal keys
    /// give the same [`Fonts`], so a Map that embeds only unchanged bundled fonts (the usual
    /// case) can share [`Fonts::bundled`].
    pub fn embedded_overrides(embedded: &Embedded) -> Vec<(String, ContentHash)> {
        static BUNDLED: OnceLock<HashMap<&'static str, ContentHash>> = OnceLock::new();
        let bundled = BUNDLED.get_or_init(|| {
            FONTS
                .iter()
                .map(|font| (font.file, ContentHash::of(font.data)))
                .collect()
        });
        embedded
            .fonts
            .iter()
            .filter(|(file, font)| bundled.get(file.as_str()) != Some(&font.data))
            .map(|(file, font)| (file.clone(), font.data))
            .collect()
    }

    fn from_sources(sources: impl Iterator<Item = fontdb::Source>) -> Self {
        let mut db = fontdb::Database::new();
        for source in sources {
            db.load_font_source(source);
        }
        db.set_serif_family(FALLBACK_FAMILY);
        db.set_sans_serif_family(FALLBACK_FAMILY);
        static DISPLAY: OnceLock<Vec<&'static str>> = OnceLock::new();
        let display = DISPLAY.get_or_init(|| {
            let mut names: Vec<&'static str> = Vec::new();
            for face in db.faces() {
                let name = &face.families[0].0;
                if name != FALLBACK_FAMILY && !names.contains(&name.as_str()) {
                    names.push(String::leak(name.clone()));
                }
            }
            names
        });
        // A fixed locale, so shaping never depends on the machine.
        let system = FontSystem::new_with_locale_and_db_and_fallback(
            "en-US".into(),
            db,
            BundledFallback { display },
        );
        Self { system }
    }

    /// The family as the fonts spell it, matched ignoring case; an unknown family is the
    /// fallback.
    pub(super) fn family_name(&self, family: &str) -> String {
        self.system
            .db()
            .faces()
            .flat_map(|face| face.families.iter())
            .find(|(name, _)| name.eq_ignore_ascii_case(family))
            .map_or_else(|| FALLBACK_FAMILY.to_owned(), |(name, _)| name.clone())
    }

    /// The weight to shape `font` at: the requested one where the family has it (or a
    /// variable range covering it), otherwise the nearest face's, picked as CSS does.
    /// cosmic-text only uses a family's own glyphs at a weight it has.
    pub(super) fn weight(&self, family: &str, font: &FontFace) -> u16 {
        let db = self.system.db();
        let query = fontdb::Query {
            families: &[Family::Name(family)],
            weight: Weight(font.weight),
            stretch: fontdb::Stretch::Normal,
            style: style(font),
        };
        let Some(id) = db.query(&query) else {
            return font.weight;
        };
        let covers = db
            .with_face_data(id, |data, index| {
                let font_ref = cosmic_text::skrifa::FontRef::from_index(data, index).ok()?;
                let axis = font_ref.axes().get_by_tag(Tag::new(b"wght"))?;
                let weight = f32::from(font.weight);
                Some(weight >= axis.min_value() && weight <= axis.max_value())
            })
            .flatten()
            .unwrap_or(false);
        match db.face(id) {
            Some(face) if !covers => face.weight.0,
            _ => font.weight,
        }
    }
}

pub(super) fn style(font: &FontFace) -> Style {
    if font.italic {
        Style::Italic
    } else {
        Style::Normal
    }
}
