use cosmic_text::FontSystem;
use cosmic_text::skrifa::instance::Size;
use cosmic_text::skrifa::outline::{DrawSettings, OutlinePen};
use cosmic_text::skrifa::prelude::*;
use lyon::math::{Point, point};
use lyon::path::builder::NoAttributes;
use lyon::path::path::BuilderImpl;

/// Where a glyph goes: its origin is `offset` from `pivot` (the middle of its advance on the
/// baseline), and the whole glyph is turned clockwise about `pivot` by the angle `sin`/`cos`.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub(super) pivot: Point,
    pub(super) offset: Point,
    pub(super) sin: f32,
    pub(super) cos: f32,
}

/// Adds one glyph's outline, placed as `placement` says.
pub(super) fn draw_glyph(
    system: &mut FontSystem,
    glyph: &cosmic_text::LayoutGlyph,
    placement: Placement,
    slant: f32,
    builder: &mut NoAttributes<BuilderImpl>,
) {
    let Some(font) = system.get_font(glyph.font_id, glyph.font_weight) else {
        return;
    };
    let Some(index) = system.db().face(glyph.font_id).map(|face| face.index) else {
        return;
    };
    let Ok(font_ref) = cosmic_text::skrifa::FontRef::from_index(font.data(), index) else {
        return;
    };
    let Some(outline) = font_ref
        .outline_glyphs()
        .get(GlyphId::new(u32::from(glyph.glyph_id)))
    else {
        return;
    };
    // The same weight the shaper used, for variable fonts.
    let location = font_ref
        .axes()
        .location([(Tag::new(b"wght"), f32::from(glyph.font_weight.0))]);
    let mut pen = Pen {
        builder,
        placement,
        slant,
        open: false,
    };
    let settings = DrawSettings::unhinted(Size::new(glyph.font_size), &location);
    if outline.draw(settings, &mut pen).is_ok() && pen.open {
        pen.builder.end(true);
    }
}

/// Turns font outlines (y up, from the glyph origin) into Label-frame paths (y down).
struct Pen<'a> {
    builder: &'a mut NoAttributes<BuilderImpl>,
    placement: Placement,
    slant: f32,
    open: bool,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Point {
        let Placement {
            pivot,
            offset,
            sin,
            cos,
        } = self.placement;
        let (x, y) = (offset.x + x + y * self.slant, offset.y - y);
        point(pivot.x + x * cos - y * sin, pivot.y + x * sin + y * cos)
    }
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.open {
            self.builder.end(true);
        }
        self.builder.begin(self.at(x, y));
        self.open = true;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.builder.line_to(self.at(x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.builder
            .quadratic_bezier_to(self.at(cx0, cy0), self.at(x, y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.builder
            .cubic_bezier_to(self.at(cx0, cy0), self.at(cx1, cy1), self.at(x, y));
    }

    fn close(&mut self) {
        if self.open {
            self.builder.end(true);
            self.open = false;
        }
    }
}
