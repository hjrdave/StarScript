//! What the Cartography tool's Windrose and Scale Bar modes draw under the pointer (#1198):
//! the Windrose or Scale bar a click would place, with a Windrose's rhumb lines, so it
//! follows the cursor before it is placed.

use eframe::egui;
use starscript_core::{Color, Point, RoseStyle};
use starscript_render::View;

use crate::editor::{CartographyMode, Editor};
use crate::handles::to_screen;

/// How opaque the preview is, so it reads as not yet placed.
const PREVIEW_OPACITY: f32 = 0.6;

/// The shapes of a preview, in Canvas units.
#[derive(Default, Debug)]
pub(super) struct Preview {
    /// Filled triangles and their colors: the star's halves.
    triangles: Vec<([Point; 3], Color)>,
    /// Filled quadrilaterals and their colors: a Scale bar's blocks.
    blocks: Vec<([Point; 4], Color)>,
    /// Line segments, their color and thickness in Canvas units: rhumb lines and a Scale
    /// bar's lines.
    lines: Vec<([Point; 2], Color, f64)>,
}

/// What a click at the Canvas point `point` would place in the Cartography tool's mode, as
/// shapes; `None` in Select mode. A rose drawn from an Asset shows as the star until placed.
pub(super) fn preview(editor: &Editor, point: Point) -> Option<Preview> {
    let mut preview = Preview::default();
    match editor.cartography_mode {
        CartographyMode::Select => return None,
        CartographyMode::Windrose => {
            let windrose = editor.next_windrose(point);
            // The default star stands in for a rose drawn from an Asset.
            let (light, dark) = star_colors(&windrose.rose)
                .or_else(|| star_colors(&RoseStyle::default()))
                .unwrap_or((Color::WHITE, Color::BLACK));
            let canvas = editor.map().canvas().rect();
            let lines = &windrose.rhumb_lines;
            let alpha = (f32::from(lines.color.a) * lines.opacity.clamp(0.0, 1.0)).round() as u8;
            let color = Color {
                a: alpha,
                ..lines.color
            };
            for segment in windrose.rhumb_segments(canvas, canvas) {
                preview.lines.push((segment, color, lines.thickness));
            }
            for star in windrose.star() {
                preview.triangles.push((star.light, light));
                preview.triangles.push((star.dark, dark));
            }
        }
        CartographyMode::ScaleBar => {
            let bar = editor.next_scale_bar(point);
            let geometry = bar.geometry(&editor.map().canvas().scale)?;
            for block in geometry.blocks {
                let color = if block.filled { bar.color } else { bar.fill };
                preview.blocks.push((block.corners, color));
            }
            for segment in geometry.lines {
                preview.lines.push((segment, bar.color, bar.thickness));
            }
        }
    }
    Some(preview)
}

/// The light and dark of a star rose; `None` for a rose drawn from an Asset.
fn star_colors(rose: &RoseStyle) -> Option<(Color, Color)> {
    match *rose {
        RoseStyle::Star { light, dark } => Some((light, dark)),
        RoseStyle::Asset { .. } => None,
    }
}

/// Draws [`preview`] under the pointer at `hover`, a screen position in the Canvas panel at
/// `origin`.
pub(super) fn paint_preview(
    painter: &egui::Painter,
    editor: &Editor,
    view: &View,
    origin: egui::Pos2,
    hover: Option<egui::Pos2>,
    ppp: f64,
) {
    let Some(hover) = hover else {
        return;
    };
    let local = hover - origin;
    let point = view.to_canvas([f64::from(local.x) * ppp, f64::from(local.y) * ppp]);
    let Some(preview) = preview(editor, point) else {
        return;
    };
    let at = |p: Point| to_screen(view, origin, ppp, p);
    let color = |c: Color| {
        egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a).gamma_multiply(PREVIEW_OPACITY)
    };
    let width = |thickness: f64| ((thickness * view.zoom / ppp) as f32).max(1.0);
    for ([a, b], c, thickness) in preview.lines {
        painter.line_segment(
            [at(a), at(b)],
            egui::Stroke::new(width(thickness), color(c)),
        );
    }
    for (corners, c) in preview.blocks {
        let points = corners.iter().map(|&p| at(p)).collect();
        painter.add(egui::Shape::convex_polygon(
            points,
            color(c),
            egui::Stroke::NONE,
        ));
    }
    let mut mesh = egui::Mesh::default();
    for (triangle, c) in preview.triangles {
        let base = mesh.vertices.len() as u32;
        for p in triangle {
            mesh.colored_vertex(at(p), color(c));
        }
        mesh.add_triangle(base, base + 1, base + 2);
    }
    painter.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::super::test_util::editor;
    use super::*;

    #[test]
    fn the_preview_is_the_windrose_a_click_would_place_with_its_rhumb_lines() {
        let mut editor = editor();
        editor.cartography_mode = CartographyMode::Windrose;
        editor.cartography_windrose.points = 4;
        let preview = preview(&editor, [100.0, 200.0]).expect("a preview");
        // Two halves per point, each with a corner at the center.
        assert_eq!(preview.triangles.len(), 8);
        assert!(
            preview
                .triangles
                .iter()
                .all(|(t, _)| t[0] == [100.0, 200.0])
        );
        // One rhumb line per point, each running out from the center.
        assert_eq!(preview.lines.len(), 4);
        assert!(
            preview
                .lines
                .iter()
                .all(|([a, _], ..)| *a == [100.0, 200.0])
        );
        editor.cartography_windrose.rhumb_lines.shown = false;
        assert!(preview_lines(&editor).is_empty());
    }

    fn preview_lines(editor: &Editor) -> Vec<([Point; 2], Color, f64)> {
        preview(editor, [100.0, 200.0]).expect("a preview").lines
    }

    #[test]
    fn the_preview_is_the_scale_bar_a_click_would_place_centered_on_it() {
        let mut editor = editor();
        editor.cartography_mode = CartographyMode::ScaleBar;
        // 40 miles in four blocks, 40 units long at a mile per unit.
        editor.cartography_scale_bar.length = 40.0;
        let preview = preview(&editor, [100.0, 100.0]).expect("a preview");
        assert_eq!(preview.blocks.len(), 4);
        let xs = preview.blocks.iter().flat_map(|(c, _)| c.map(|p| p[0]));
        let (min, max) = xs.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
        assert_eq!((min, max), (80.0, 120.0));
    }

    #[test]
    fn select_mode_previews_nothing() {
        let editor = editor();
        assert!(preview(&editor, [0.0, 0.0]).is_none());
    }
}
