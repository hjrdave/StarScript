use cosmic_text::{Attrs, Buffer, Family, Metrics, Shaping, Weight};
use starscript_core::{Align, FontFace, ResolvedLabel};
use starscript_fonts::{FALLBACK_FAMILY, LABEL_FAMILIES};

use super::*;
use crate::vector::{FillRule, Paint};

fn label(text: &str, family: &str) -> ResolvedLabel {
    ResolvedLabel {
        text: text.into(),
        font: FontFace {
            family: family.into(),
            ..FontFace::default()
        },
        size: 100.0,
        ..ResolvedLabel::default()
    }
}

fn width(layout: &LabelLayout) -> f64 {
    let [min, max] = layout.bounds();
    max[0] - min[0]
}

#[test]
fn carets_stand_between_characters_on_each_line() {
    let mut fonts = Fonts::bundled();
    let family = LABEL_FAMILIES[0];
    let label = label("ab\nab", family);
    let layout = LabelLayout::shape(&mut fonts, &label);
    let x = |index| layout.caret(&label, index).map(|c| c[0][0]);
    let (start, middle, end) = (x(0).unwrap(), x(1).unwrap(), x(2).unwrap());
    assert!(start < middle && middle < end);
    // The second line starts again at the left, below the first.
    assert_eq!(x(3), Some(start));
    let (top, below) = (layout.caret(&label, 0), layout.caret(&label, 3));
    assert!(below.unwrap()[0][1] > top.unwrap()[0][1]);
    assert_eq!(layout.caret(&label, 99), None);
    // A selection of "b\nc" covers the end of one line and the start of the next.
    assert_eq!(layout.selection(&label, 1, 4).len(), 2);
    assert!(layout.selection(&label, 2, 2).is_empty());
    // The stop nearest the middle of the first line's "ab" is the one between them.
    assert_eq!(
        layout.nearest_index(&label, [middle, top.unwrap()[0][1] + 5.0]),
        Some(1)
    );
}

/// Which family drew each glyph of `label`, as the fonts spell it.
fn families(fonts: &mut Fonts, label: &ResolvedLabel) -> Vec<String> {
    let family = fonts.family_name(&label.font.family);
    let weight = fonts.weight(&family, &label.font);
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(100.0, 120.0));
    let attrs = Attrs::new()
        .family(Family::Name(&family))
        .weight(Weight(weight));
    buffer.set_text(&label.text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut fonts.system, false);
    let ids: Vec<_> = buffer
        .layout_runs()
        .flat_map(|run| run.glyphs.iter().map(|g| g.font_id))
        .collect();
    ids.into_iter()
        .map(|id| fonts.system.db().face(id).unwrap().families[0].0.clone())
        .collect()
}

#[test]
fn every_bundled_family_draws_ascii() {
    let mut fonts = Fonts::bundled();
    for family in LABEL_FAMILIES {
        let layout = LabelLayout::shape(&mut fonts, &label("Hamlet", family));
        assert_eq!(layout.missing_glyphs(), 0, "{family}");
        assert!(width(&layout) > 100.0, "{family} drew something");
        assert!(
            families(&mut fonts, &label("Hamlet", family))
                .iter()
                .all(|used| used.eq_ignore_ascii_case(family)),
            "{family} drew its own glyphs"
        );
    }
}

#[test]
fn missing_characters_fall_back_to_noto_serif_without_boxes() {
    let mut fonts = Fonts::bundled();
    for family in LABEL_FAMILIES {
        let label = label("Ærendál", family);
        let layout = LabelLayout::shape(&mut fonts, &label);
        assert_eq!(layout.missing_glyphs(), 0, "{family}");
        for used in families(&mut fonts, &label) {
            assert!(
                used.eq_ignore_ascii_case(family) || used == FALLBACK_FAMILY,
                "{family} fell back to {used}"
            );
        }
    }
    // Characters only Noto Serif has come from it.
    let greek = label("Ωμέγα", "Uncial Antiqua");
    assert!(
        families(&mut fonts, &greek)
            .iter()
            .any(|f| f == FALLBACK_FAMILY)
    );
    assert_eq!(LabelLayout::shape(&mut fonts, &greek).missing_glyphs(), 0);
}

#[test]
fn weights_a_family_lacks_use_its_nearest_face() {
    let mut fonts = Fonts::bundled();
    // MedievalSharp has only a 500 face; Labels default to 400.
    let mut text = label("Hamlet", "MedievalSharp");
    assert!(
        families(&mut fonts, &text)
            .iter()
            .all(|f| f == "MedievalSharp")
    );
    text.font.weight = 900;
    assert!(
        families(&mut fonts, &text)
            .iter()
            .all(|f| f == "MedievalSharp")
    );
    // Almendra has a bold face, and Cinzel a variable weight axis.
    text.font.family = "Almendra".into();
    text.font.weight = 700;
    assert_eq!(fonts.weight("Almendra", &text.font), 700);
    text.font.weight = 600;
    assert_eq!(fonts.weight("Almendra", &text.font), 700);
    text.font.family = "Cinzel".into();
    assert_eq!(fonts.weight("Cinzel", &text.font), 600);
}

#[test]
fn unknown_families_use_the_fallback() {
    let mut fonts = Fonts::bundled();
    let label = label("Thule", "Comic Sans");
    assert_eq!(LabelLayout::shape(&mut fonts, &label).missing_glyphs(), 0);
    assert!(
        families(&mut fonts, &label)
            .iter()
            .all(|f| f == FALLBACK_FAMILY)
    );
}

#[test]
fn characters_no_font_has_are_counted_and_not_drawn() {
    let mut fonts = Fonts::bundled();
    let layout = LabelLayout::shape(&mut fonts, &label("A\u{e000}B", "Cinzel"));
    assert_eq!(layout.missing_glyphs(), 1);
}

#[test]
fn lines_stack_by_line_height_and_center_on_the_position() {
    let mut fonts = Fonts::bundled();
    let mut two = label("North\nSea", "Cinzel");
    two.line_height = 1.5;
    let [min, max] = LabelLayout::shape(&mut fonts, &two).bounds();
    assert!((max[1] - min[1] - 300.0).abs() < 1e-3, "two lines of 150");
    assert!((min[1] + max[1]).abs() < 1e-3, "centered vertically");
    assert!((min[0] + max[0]).abs() < 1e-3, "centered horizontally");
}

#[test]
fn alignment_puts_the_position_at_the_left_or_right_edge() {
    let mut fonts = Fonts::bundled();
    let mut text = label("Westmarch\nby the sea", "Almendra");
    text.align = Align::Left;
    let left = LabelLayout::shape(&mut fonts, &text).bounds();
    text.align = Align::Right;
    let right = LabelLayout::shape(&mut fonts, &text).bounds();
    assert!(left[0][0].abs() < 1e-3);
    assert!(right[1][0].abs() < 1e-3);
    assert!(
        (left[1][0] + right[0][0]).abs() < 1e-3,
        "same width either way"
    );
}

#[test]
fn carets_selection_and_picking_follow_an_arch() {
    let mut fonts = Fonts::bundled();
    let mut text = label("Sea of Storms", "Cinzel");
    text.arch = 0.5;
    let layout = LabelLayout::shape(&mut fonts, &text);
    let n = text.text.chars().count();
    let (first, mid, last) = (
        layout.caret(&text, 0).unwrap(),
        layout.caret(&text, n / 2).unwrap(),
        layout.caret(&text, n).unwrap(),
    );
    // An arch up: the ends sit lower than the middle, and the carets lean outwards.
    assert!(first[0][1] > mid[0][1] + 10.0 && last[0][1] > mid[0][1] + 10.0);
    assert!(first[0][0] != first[1][0], "the end caret is tilted");
    // Every caret picks itself.
    for i in 0..=n {
        let c = layout.caret(&text, i).unwrap();
        let middle = [(c[0][0] + c[1][0]) / 2.0, (c[0][1] + c[1][1]) / 2.0];
        assert_eq!(layout.nearest_index(&text, middle), Some(i));
    }
    // The selection is several slices, and the ends of it lie off a straight line.
    let quads = layout.selection(&text, 0, n);
    assert!(quads.len() > 1);
    let ys: Vec<f64> = quads.iter().map(|q| q[0][1]).collect();
    assert!(ys[0] > ys[ys.len() / 2] + 10.0);
}

#[test]
fn arch_bends_lines_up_or_down_and_zero_leaves_them_straight() {
    let mut fonts = Fonts::bundled();
    let mut text = label("Sea of Storms", "Cinzel");
    let flat = LabelLayout::shape(&mut fonts, &text);
    text.arch = 0.5;
    let up = LabelLayout::shape(&mut fonts, &text);
    text.arch = -0.5;
    let down = LabelLayout::shape(&mut fonts, &text);
    let height = |l: &LabelLayout| l.bounds()[1][1] - l.bounds()[0][1];
    assert!(
        height(&up) > height(&flat) + 10.0,
        "bending adds height {} {}",
        height(&up),
        height(&flat)
    );
    // The line box isn't symmetric about the baseline, so the two aren't exact mirrors.
    assert!(
        (height(&up) - height(&down)).abs() < height(&up) * 0.1,
        "alike either way {} {}",
        height(&up),
        height(&down)
    );
    // An arch up lowers the ends below the middle; a sag raises them.
    let [flat_min, flat_max] = flat.bounds();
    assert!(up.bounds()[1][1] > flat_max[1] + 10.0);
    assert!(down.bounds()[0][1] < flat_min[1] - 10.0);
}

#[test]
fn letter_spacing_widens_by_the_gaps_between_characters() {
    let mut fonts = Fonts::bundled();
    let mut text = label("ABCDE", "Cinzel");
    let tight = width(&LabelLayout::shape(&mut fonts, &text));
    text.letter_spacing = 0.5;
    let spaced = width(&LabelLayout::shape(&mut fonts, &text));
    // Four gaps of half an em at 100 units.
    assert!((spaced - tight - 200.0).abs() < 0.5, "{tight} -> {spaced}");
}

#[test]
fn all_caps_draws_capitals_but_keeps_the_text() {
    let mut fonts = Fonts::bundled();
    let mut text = label("Ærendál", "IM Fell Double Pica");
    let lower = width(&LabelLayout::shape(&mut fonts, &text));
    text.all_caps = true;
    assert_eq!(text.display_text(), "ÆRENDÁL");
    assert_eq!(text.text, "Ærendál");
    let caps = width(&LabelLayout::shape(&mut fonts, &text));
    assert!(caps > lower);
    assert_ne!(
        LayoutKey::of(&text),
        LayoutKey::of(&ResolvedLabel {
            all_caps: false,
            ..text
        })
    );
}

#[test]
fn picking_follows_rotation() {
    let mut fonts = Fonts::bundled();
    let mut text = label("Long Road", "Cinzel");
    text.position = [1000.0, 500.0];
    let layout = LabelLayout::shape(&mut fonts, &text);
    let half = width(&layout) / 2.0;
    let end = [1000.0 + half * 0.9, 500.0];
    assert!(layout.contains(&text, end));
    text.rotation = 90.0;
    assert!(!layout.contains(&text, end));
    // Clockwise: the end of the text now points down.
    assert!(layout.contains(&text, [1000.0, 500.0 + half * 0.9]));
    let corners = layout.corners(&text);
    assert!(corners[1][1] > corners[0][1], "top-right is below top-left");
}

#[test]
fn local_and_canvas_frames_invert() {
    let text = ResolvedLabel {
        position: [12.0, -7.0],
        rotation: 33.0,
        ..label("x", "Cinzel")
    };
    let back = to_local(&text, to_canvas(&text, [5.0, 9.0]));
    assert!((back[0] - 5.0).abs() < 1e-9 && (back[1] - 9.0).abs() < 1e-9);
}

#[test]
fn the_halo_is_a_stroke_under_the_fill() {
    let mut fonts = Fonts::bundled();
    let mut text = label("Isle", "Cinzel");
    let layout = LabelLayout::shape(&mut fonts, &text);
    assert_eq!(layout.group(&text, 1.0).shapes.len(), 1);
    text.halo.width = 4.0;
    let group = layout.group(&text, 0.5);
    assert_eq!(group.shapes[0].paint, Paint::Fill(FillRule::NonZero));
    assert_eq!(group.shapes[1].paint, Paint::Stroke { width: 8.0 });
    assert_eq!(group.shapes[0].color.a, 128);
}
