//! The Frame tab: the Frame around the Canvas (ADR 0041) as a gallery of styles, then the
//! "Customize <style>" row and its fields (docs/design/presets.md).

use eframe::egui;
use lyon::math::point;
use lyon::path::Path;
use lyon::tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
};
use starscript_core::{
    Canvas, Color, Command, DistanceUnit, Frame, FrameMargin, FrameStyle, Scale,
};

use super::super::PropertiesPanel;
use super::super::shore_presets::{thumbnail_button_with, thumbnail_grid, thumbnail_size};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec};
use crate::theme;

/// The Canvas the thumbnails draw on, in Canvas units: smaller than the presets are sized for,
/// so the band shows thicker than it does on a Map.
const THUMBNAIL_CANVAS: [u32; 2] = [960, 640];

/// The name a gallery shows for `style`.
fn style_name(style: FrameStyle) -> &'static str {
    match style {
        FrameStyle::Line => "Line",
        FrameStyle::DoubleLine => "Double Line",
        FrameStyle::Checkered => "Checkered",
        FrameStyle::SteppedCorners => "Stepped",
        FrameStyle::ScoopedCorners => "Scooped",
        FrameStyle::Diamonds => "Diamonds",
        FrameStyle::GreekKey => "Greek Key",
        FrameStyle::Rope => "Rope",
        FrameStyle::Waves => "Waves",
        FrameStyle::GildedMolding => "Gilded",
    }
}

/// The full name of `style`, for the Customize row.
fn full_name(style: FrameStyle) -> &'static str {
    match style {
        FrameStyle::SteppedCorners => "Stepped Corners",
        FrameStyle::ScoopedCorners => "Scooped Corners",
        FrameStyle::GildedMolding => "Gilded Molding",
        style => style_name(style),
    }
}

impl PropertiesPanel {
    /// The Frame tab. Picking a style gives the Canvas a Frame in that style's defaults, and
    /// None removes it; each is one Undo step. The Customize row opens the Frame's fields.
    pub(super) fn frame_tab(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let canvas = editor.map().canvas().clone();
        let current = editor.map().frame().cloned();
        let customize = egui::Id::unique("map panel customize frame");
        let mut picked: Option<Option<FrameStyle>> = None;
        let mut reset = false;
        prop_widgets::plain_section(ui, "Frame", |ui| {
            let size = thumbnail_size(ui, THUMBNAIL_CANVAS);
            let style = current.as_ref().map(|frame| frame.style);
            thumbnail_grid(ui, |ui| {
                if thumbnail_button_with(ui, "None", size, style.is_none(), false, |ui, rect| {
                    paint_thumbnail(ui, rect, None);
                }) {
                    picked = Some(None);
                }
                for each in FrameStyle::ALL {
                    let on = style == Some(each);
                    let modified = on
                        && current
                            .as_ref()
                            .is_some_and(|frame| *frame != Frame::preset(each, &canvas));
                    let clicked = thumbnail_button_with(
                        ui,
                        style_name(each),
                        size,
                        on,
                        modified,
                        |ui, rect| paint_thumbnail(ui, rect, Some(each)),
                    );
                    if clicked {
                        // The chosen thumbnail opens or closes Customize; only the reset puts
                        // the preset back (docs/design/presets.md).
                        if on {
                            prop_widgets::toggle_disclosure(ui, customize);
                        } else {
                            picked = Some(Some(each));
                        }
                    }
                }
            });
            let Some(frame) = &current else {
                return;
            };
            let preset = Frame::preset(frame.style, &canvas);
            let name = full_name(frame.style);
            let row = prop_widgets::customize_row(ui, customize, name, *frame != preset);
            reset = row.reset;
            if row.open {
                let mut next = frame.clone();
                let edit = frame_fields(ui, &mut next, &canvas);
                self.live.apply(editor, edit, "Change Frame", || {
                    set_frame(Some(next.clone()))
                });
            }
        });
        let style = current.as_ref().map(|frame| frame.style);
        let picked = picked.or(reset.then_some(style));
        if let Some(style) = picked {
            let frame = style.map(|style| Frame::preset(style, &canvas));
            let _ = editor.run(set_frame(frame));
        }
    }
}

fn set_frame(frame: Option<Frame>) -> Command {
    Command::SetFrame {
        frame: frame.map(Box::new),
    }
}

/// Width, Inset, Opacity, Color, the second color in the styles that have one, and the Margin.
/// Width and Inset reach further on a Canvas large enough that the presets grow past them.
fn frame_fields(ui: &mut egui::Ui, frame: &mut Frame, canvas: &Canvas) -> Edit {
    let reach = Frame::size_scale(canvas).max(1.0);
    let mut width = frame.width;
    let mut inset = frame.inset;
    let mut opacity = f64::from(frame.opacity) * 100.0;
    let spec = |label| ScrubSpec::new(label).step(1.0).decimals(0);
    let edits = [
        prop_widgets::scrub_field(ui, &mut width, &spec("Width").range(8.0, 240.0 * reach)),
        prop_widgets::scrub_field(ui, &mut inset, &spec("Inset").range(0.0, 240.0 * reach)),
        prop_widgets::scrub_field(
            ui,
            &mut opacity,
            &spec("Opacity").range(0.0, 100.0).unit("%"),
        ),
    ];
    frame.width = width.max(1.0);
    frame.inset = inset.max(0.0);
    frame.opacity = (opacity / 100.0).clamp(0.0, 1.0) as f32;
    let mut edit = edits.into_iter().fold(Edit::default(), super::merge_edits);
    edit = super::merge_edits(edit, color_row(ui, "Color", &mut frame.color));
    if frame.style.uses_second_color() {
        let second = color_row(ui, "Second color", &mut frame.second_color);
        edit = super::merge_edits(edit, second);
    }
    let mut margin = frame.margin.color_on(canvas);
    let response = prop_widgets::swatch(ui, "Margin", &mut margin, true, Provenance::Plain);
    if response.change.is_some() {
        frame.margin = match margin {
            Some(color) => FrameMargin::Color { color },
            None => FrameMargin::None,
        };
    }
    super::merge_edits(edit, response.edit)
}

pub(super) fn color_row(ui: &mut egui::Ui, label: &str, color: &mut Color) -> Edit {
    let mut value = Some(*color);
    let edit = prop_widgets::swatch(ui, label, &mut value, false, Provenance::Plain).edit;
    *color = value.unwrap_or(*color);
    edit
}

/// A small parchment Canvas with `style`'s Frame on it, or bare for None.
fn paint_thumbnail(ui: &egui::Ui, rect: egui::Rect, style: Option<FrameStyle>) {
    let paper = Color::rgb(0xde, 0xd4, 0xbc);
    ui.painter()
        .rect_filled(rect, theme::RADIUS_FIELD, to_egui(paper));
    let Some(style) = style else {
        return;
    };
    let [w, h] = THUMBNAIL_CANVAS;
    let mut canvas = Canvas::new(w, h, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background.water = paper;
    // Sized as on a full-size Map, then drawn on the small Canvas.
    let sized = Canvas::new(3600, 2400, Scale::new(1.0, DistanceUnit::Miles));
    let frame = Frame {
        margin: FrameMargin::None,
        ..Frame::preset(style, &sized)
    };
    let Some(geometry) = frame.geometry(&canvas) else {
        return;
    };
    let scale = rect.width() / w as f32;
    for piece in &geometry.band {
        let mut builder = Path::builder();
        for ring in &piece.rings {
            let mut points = ring
                .iter()
                .map(|&[x, y]| point(rect.min.x + x as f32 * scale, rect.min.y + y as f32 * scale));
            let Some(first) = points.next() else {
                continue;
            };
            builder.begin(first);
            for p in points {
                builder.line_to(p);
            }
            builder.close();
        }
        let mut buffers: VertexBuffers<egui::Pos2, u32> = VertexBuffers::new();
        let options = FillOptions::tolerance(0.1).with_fill_rule(FillRule::NonZero);
        let done = FillTessellator::new().tessellate_path(
            &builder.build(),
            &options,
            &mut BuffersBuilder::new(&mut buffers, |vertex: FillVertex| {
                let p = vertex.position();
                egui::pos2(p.x, p.y)
            }),
        );
        if done.is_err() {
            continue;
        }
        let color = to_egui(piece.color);
        let mesh = egui::Mesh {
            indices: buffers.indices,
            vertices: buffers
                .vertices
                .into_iter()
                .map(|pos| egui::epaint::Vertex {
                    pos,
                    uv: egui::epaint::WHITE_UV,
                    color,
                })
                .collect(),
            ..Default::default()
        };
        ui.painter().add(mesh);
    }
}

fn to_egui(color: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}
