//! What the New Map dialog paints: the template cards, and the water and sample island that
//! stand in for a Map of a template.

use eframe::egui;
use starscript_core::MapTemplate;

use crate::theme;

/// The size of a template card: its thumbnail, and its name under it. Three and their gaps fill
/// the settings' column.
pub(super) const CARD: egui::Vec2 = egui::vec2(109.0, 68.0 + CARD_NAME_HEIGHT);
const CARD_NAME_HEIGHT: f32 = 26.0;

/// The largest rectangle with the given width ÷ height ratio centered in `outer`.
pub(super) fn fit(outer: egui::Rect, aspect: f32) -> egui::Rect {
    let mut size = egui::vec2(outer.width(), outer.width() / aspect);
    if size.y > outer.height() {
        size = egui::vec2(outer.height() * aspect, outer.height());
    }
    egui::Rect::from_center_size(outer.center(), size)
}

/// One selectable card: the template's look and its name, cut short when it doesn't fit.
pub(super) fn template_card(
    ui: &mut egui::Ui,
    template: &MapTemplate,
    selected: bool,
) -> egui::Response {
    let p = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(CARD, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, template.name())
    });
    let thumb = egui::Rect::from_min_size(rect.min, egui::vec2(CARD.x, CARD.y - CARD_NAME_HEIGHT));
    let radius = egui::CornerRadius::same(theme::RADIUS_BUTTON);
    ui.painter().rect_filled(rect, radius, p.bg_field);
    paint_template(ui.painter(), thumb.shrink(2.0), template);
    let stroke = if selected {
        egui::Stroke::new(2.0, p.gold)
    } else if response.hovered() {
        egui::Stroke::new(1.0, p.hover_stroke)
    } else {
        egui::Stroke::new(1.0, p.border_strong)
    };
    ui.painter()
        .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    let text = if selected {
        p.text_primary
    } else {
        p.text_secondary
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        template.name().to_owned(),
        egui::FontId::new(theme::BODY, theme::ui_family()),
        text,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0 * theme::SPACING[1]);
    let name = ui.painter().layout_job(job);
    let cut = name.elided;
    let center = egui::pos2(rect.center().x, thumb.max.y + CARD_NAME_HEIGHT / 2.0);
    ui.painter().galley(center - name.size() / 2.0, name, text);
    if cut {
        response.on_hover_text(template.name())
    } else {
        response
    }
}

pub(super) fn color(c: starscript_core::Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Paints the water of a Map of `template` into `rect`, with its texture's light and dark
/// mottling.
pub(super) fn paint_water(painter: &egui::Painter, rect: egui::Rect, template: &MapTemplate) {
    let painter = painter.with_clip_rect(rect);
    let background = template.background();
    painter.rect_filled(rect, 0.0, color(background.water));
    // Soft blotches stand in for the noise; a fixed pattern, so the preview doesn't flicker.
    let texture = &background.texture;
    let strength = texture.strength.clamp(0.0, 1.0);
    let spread = (rect.width() / 5.0) * texture.scale.clamp(0.25, 4.0);
    for i in 0..14 {
        let t = i as f32;
        let at = egui::pos2(
            rect.min.x + rect.width() * ((t * 0.37 + 0.11).fract()),
            rect.min.y + rect.height() * ((t * 0.61 + 0.29).fract()),
        );
        let tint = if i % 2 == 0 {
            texture.light
        } else {
            texture.dark
        };
        let alpha = (strength * 110.0) as u8;
        let tint = egui::Color32::from_rgba_unmultiplied(tint.r, tint.g, tint.b, alpha);
        let radius = spread * (0.9 + 0.6 * ((t * 0.53).fract()));
        painter.add(blotch(at, radius, tint));
    }
}

/// A round blotch of `tint` that fades out to nothing at `radius`, so it has no edge to see.
fn blotch(center: egui::Pos2, radius: f32, tint: egui::Color32) -> egui::Mesh {
    const SIDES: u32 = 48;
    /// How far out each ring is, as a part of the radius, and how much of the tint it has.
    const RINGS: [(f32, f32); 4] = [(0.25, 0.85), (0.5, 0.5), (0.75, 0.15), (1.0, 0.0)];
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, tint);
    for (out, strength) in RINGS {
        let color = tint.gamma_multiply(strength);
        for side in 0..SIDES {
            let angle = side as f32 / SIDES as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(center + egui::Vec2::angled(angle) * radius * out, color);
        }
    }
    let vertex = |ring: u32, side: u32| 1 + ring * SIDES + side % SIDES;
    for side in 0..SIDES {
        mesh.add_triangle(0, vertex(0, side), vertex(0, side + 1));
        for ring in 1..RINGS.len() as u32 {
            let (inner, outer) = (ring - 1, ring);
            mesh.add_triangle(
                vertex(inner, side),
                vertex(outer, side),
                vertex(outer, side + 1),
            );
            mesh.add_triangle(
                vertex(inner, side),
                vertex(outer, side + 1),
                vertex(inner, side + 1),
            );
        }
    }
    mesh
}

/// Paints a small stand-in for a Map of `template` into `rect`: its water, and an island in the
/// template's land fill with its shore.
fn paint_template(painter: &egui::Painter, rect: egui::Rect, template: &MapTemplate) {
    paint_water(painter, rect, template);
    let painter = painter.with_clip_rect(rect);
    let defaults = template.defaults();
    let shore = &defaults.shore;
    let center = rect.center();
    let radius = egui::vec2(rect.width() * 0.3, rect.height() * 0.32);
    let blob = |grow: f32| -> Vec<egui::Pos2> {
        (0..48)
            .map(|k| {
                let a = k as f32 / 48.0 * std::f32::consts::TAU;
                let wobble = 1.0 + 0.08 * (3.0 * a).sin() + 0.05 * (5.0 * a + 1.0).sin();
                center + egui::vec2(a.cos() * radius.x, a.sin() * radius.y) * wobble * grow
            })
            .collect()
    };
    painter.add(egui::Shape::convex_polygon(
        blob(1.18),
        color(shore.shading.color),
        egui::Stroke::NONE,
    ));
    let width = (shore.outline.width as f32).clamp(0.5, 2.0);
    painter.add(egui::Shape::convex_polygon(
        blob(1.0),
        color(defaults.land_fill),
        egui::Stroke::new(width, color(shore.outline.color)),
    ));
}
