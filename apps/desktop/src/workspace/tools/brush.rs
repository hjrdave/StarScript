//! The land and water brushes.

use eframe::egui;
use lyon::math::point;
use lyon::path::Path;
use lyon::tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
};
use starscript_core::land::{self, BrushStroke};
use starscript_core::{MultiPolygon, Point};
use starscript_render::View;

use super::{CanvasFrame, ToolId, ToolState};
use crate::editor::Editor;

/// A land brush stroke in progress. Nothing changes in the Map until it is released; until
/// then an overlay shows the area it covers.
pub(super) struct Stroke {
    /// The pointer's path in Canvas units, from where the button went down.
    pub(super) points: Vec<Point>,
    pub(super) erase: bool,
    /// The Water Brush's Lake shape, seed and all, as the stroke started, for a water stroke that
    /// paints: the preview and the commit trace the same Lake. `None` for land and erasing.
    pub(super) lake: Option<land::LakeShape>,
    /// The overlay as last computed, and how many points it covers.
    pub(super) preview: Option<(usize, MultiPolygon)>,
}

/// A Raise or Lower stroke in progress. The Map doesn't change until it is released; the
/// stroke's field grows only over the area its dabs reach (ADR 0024).
pub(super) struct SculptDrag {
    sculpt: land::Sculpt,
    /// The pointer's last point taken, in Canvas units.
    last: Point,
    /// How many points the stroke has taken, and the overlay as of that many.
    taken: usize,
    pub(super) preview: Option<(usize, MultiPolygon)>,
}

/// The Lake the next Water Brush click would paint, centered on the Canvas origin, and what it
/// was traced with: the cursor shows it until the brush, its settings or the seed change.
pub(super) struct LakeCursor {
    radius: f64,
    tolerance: f64,
    shape: land::LakeShape,
    region: MultiPolygon,
}

/// How closely a stroke of `radius` is traced at the view's zoom: the cursor's Lake and the
/// stroke's both use it, so the cursor shows what a click commits.
fn stroke_tolerance(radius: f64, view: &View) -> f64 {
    land::simplify_tolerance(radius, 1.0 / view.zoom)
}

/// The Lake a Water Brush click at the Canvas origin would paint, traced again only when the
/// brush size, zoom, Irregularity, Detail or seed has changed since `cache` was filled.
pub(super) fn next_lake<'a>(
    cache: &'a mut Option<LakeCursor>,
    editor: &Editor,
    view: &View,
) -> &'a MultiPolygon {
    let radius = editor.brush_size_of(ToolId::WaterBrush, false) / 2.0;
    let tolerance = stroke_tolerance(radius, view);
    let shape = editor.map().brush_settings.lake_shape();
    let stale = cache
        .as_ref()
        .is_none_or(|c| c.radius != radius || c.tolerance != tolerance || c.shape != shape);
    if stale {
        *cache = None;
    }
    let cursor = cache.get_or_insert_with(|| LakeCursor {
        radius,
        tolerance,
        shape,
        region: land::lake_region(&[[0.0, 0.0]], radius, tolerance, shape),
    });
    &cursor.region
}

/// Paint land by dragging, or erase with the erase modifier held. Each stroke is one Undo
/// step, made on release; Escape drops a stroke in progress. The brush rules (what merges,
/// what is created, what is erased) live in [`land::brush_command`], or with `water`, in
/// [`land::water_command`].
pub(super) fn land_brush(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
    water: bool,
) -> Option<egui::CursorIcon> {
    if !water && editor.sculpting() {
        return sculpt_brush(editor, view, state, input);
    }
    let erase_held = input.alt != editor.erase_default;
    let radius = editor.brush_size_of(editor.active_tool, erase_held) / 2.0;
    let cursor = input.hovered.then_some(egui::CursorIcon::Crosshair);

    // A click is a stroke of one point: a single dab.
    let pressed = input.drag_started || input.clicked;
    if pressed
        && state.stroke.is_none()
        && !editor.gesture_open()
        && let Some(origin) = input.press_origin.or(input.pointer_pos)
    {
        let label = if water {
            Editor::water_label(erase_held)
        } else {
            editor.brush_label(erase_held)
        };
        let tool = editor.active_tool;
        if state.begin_held(editor, tool, label) {
            let lake = (water && !erase_held).then(|| editor.map().brush_settings.lake_shape());
            state.stroke = Some(Stroke {
                points: vec![input.canvas_point(view, origin)],
                erase: erase_held,
                lake,
                preview: None,
            });
        }
    }

    // Escape rolled the gesture back: drop the stroke.
    if state.stroke.is_some() && !state.holds_open(editor) {
        state.stroke = None;
    }
    let Some(stroke) = &mut state.stroke else {
        return cursor;
    };
    if let Some(pos) = input.pointer_pos {
        let point = input.canvas_point(view, pos);
        // A tenth of the radius, but at least a screen pixel, keeps the path light. A Lake
        // takes a point a quarter radius on, as its outline is traced from those alone, so
        // the preview reruns less often.
        let step = if stroke.lake.is_some() { 0.25 } else { 0.1 };
        let spacing = (radius * step).max(1.0 / view.zoom);
        if let Some(&last) = stroke.points.last()
            && (point[0] - last[0]).hypot(point[1] - last[1]) >= spacing
        {
            stroke.points.push(point);
        }
    }

    let tolerance = stroke_tolerance(radius, view);
    // Irregularity is the Land Brush's; the Water Brush erases round strokes.
    let irregularity = if water {
        0.0
    } else {
        editor.land_settings(erase_held).irregularity
    };
    let finished = |stroke: &Stroke| {
        let start = stroke.points.first().copied().unwrap_or_default();
        let region = match stroke.lake {
            // A Lake from the seed the stroke started with, so the preview and the commit agree.
            Some(shape) => land::lake_region(&stroke.points, radius, tolerance, shape),
            // Seeded by where the stroke starts, so the preview and the commit agree.
            None => land::irregular_region(
                &stroke.points,
                radius,
                tolerance,
                irregularity,
                seed_at(start),
            ),
        };
        BrushStroke {
            region,
            start,
            erase: stroke.erase,
        }
    };
    let released = input.drag_stopped || input.clicked;
    if !released
        && stroke
            .preview
            .as_ref()
            .is_none_or(|(n, _)| *n != stroke.points.len())
    {
        // The shore the release would commit, rough as it will be, once per change.
        let area = editor
            .brush_preview(finished(stroke), water)
            .unwrap_or_default();
        stroke.preview = Some((stroke.points.len(), area));
    }
    if released && let Some(stroke) = state.stroke.take() {
        let finished = finished(&stroke);
        if let Some(id) = state.take_held() {
            if water {
                editor.finish_water_stroke(id, finished);
            } else {
                editor.finish_brush_stroke(id, finished);
            }
        }
    }
    cursor
}

/// Raise land by dragging, or lower it with the erase modifier held (in Lower, the other way
/// round): each pass builds up or wears down a little. Each stroke is one Undo step, made on
/// release; Escape drops it. The rules are [`land::Sculpt`]'s.
fn sculpt_brush(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    let lower = input.alt != editor.erase_default;
    let cursor = input.hovered.then_some(egui::CursorIcon::Crosshair);
    let pressed = input.drag_started || input.clicked;
    if pressed
        && state.sculpt.is_none()
        && !editor.gesture_open()
        && let Some(origin) = input.press_origin.or(input.pointer_pos)
    {
        let tool = editor.active_tool;
        if state.begin_held(editor, tool, Editor::sculpt_label(lower)) {
            let start = input.canvas_point(view, origin);
            let mut sculpt = editor.begin_sculpt(lower, 1.0 / view.zoom);
            sculpt.extend(editor.map(), &[start]);
            state.sculpt = Some(SculptDrag {
                sculpt,
                last: start,
                taken: 1,
                preview: None,
            });
        }
    }
    if state.sculpt.is_some() && !state.holds_open(editor) {
        state.sculpt = None;
    }
    let Some(drag) = &mut state.sculpt else {
        return cursor;
    };
    if let Some(pos) = input.pointer_pos {
        let point = input.canvas_point(view, pos);
        // Within a screen pixel of the last point adds nothing a dab would notice.
        if (point[0] - drag.last[0]).hypot(point[1] - drag.last[1]) >= 1.0 / view.zoom {
            drag.sculpt.extend(editor.map(), &[point]);
            drag.last = point;
            drag.taken += 1;
        }
    }
    let released = input.drag_stopped || input.clicked;
    if !released && drag.preview.as_ref().is_none_or(|(n, _)| *n != drag.taken) {
        let area = editor.sculpt_preview(&drag.sculpt).unwrap_or_default();
        drag.preview = Some((drag.taken, area));
    }
    if released
        && let Some(drag) = state.sculpt.take()
        && let Some(id) = state.take_held()
    {
        editor.finish_sculpt_stroke(id, &drag.sculpt);
    }
    cursor
}

/// A seed for a stroke's Irregularity from where it starts, so each dab gets its own shape.
fn seed_at(start: Point) -> u32 {
    let bits = start[0].to_bits() ^ start[1].to_bits().rotate_left(32);
    (bits ^ (bits >> 32)) as u32
}

/// Draws the brush's outline under the pointer, and the area a stroke in progress covers. The
/// Water Brush, painting Lakes, shows the Lake its next click makes instead of a ring.
pub(super) fn paint_brush(
    painter: &egui::Painter,
    editor: &Editor,
    view: &View,
    state: &mut ToolState,
    origin: egui::Pos2,
    hover: Option<egui::Pos2>,
    ppp: f64,
) {
    if !matches!(editor.active_tool, ToolId::LandBrush | ToolId::WaterBrush) {
        return;
    }
    // The lasso draws its own outline, and Select mode has the selection's box instead.
    if super::lassoing(editor) || editor.land_selecting() {
        return;
    }
    let palette = crate::theme::palette(painter.ctx());
    let erase_held = painter.ctx().input(|i| i.modifiers.alt) != editor.erase_default;
    let sculpting = editor.active_tool == ToolId::LandBrush && editor.sculpting();
    let erasing = if sculpting {
        state
            .sculpt
            .as_ref()
            .map_or(erase_held, |d| d.sculpt.lowers())
    } else {
        state.stroke.as_ref().map_or(erase_held, |s| s.erase)
    };
    let (fill, line) = if erasing {
        (palette.danger.gamma_multiply(0.3), palette.danger)
    } else {
        (palette.gold.gamma_multiply(0.25), palette.gold)
    };
    let radius = editor.brush_size_of(editor.active_tool, erasing) / 2.0;
    let preview = if sculpting {
        state.sculpt.as_ref().and_then(|d| d.preview.as_ref())
    } else {
        state.stroke.as_ref().and_then(|s| s.preview.as_ref())
    };
    if let Some((_, preview)) = preview {
        let to_screen = |p: Point| crate::handles::to_screen(view, origin, ppp, p);
        paint_region(painter, preview, fill, line, to_screen);
    }
    let shows_lake = editor.active_tool == ToolId::WaterBrush && !erasing && state.stroke.is_none();
    if let Some(pos) = hover {
        if shows_lake {
            // The Lake centered on the pointer, where a click there would put it.
            let scale = view.zoom / ppp;
            let to_screen =
                |p: Point| pos + egui::vec2((p[0] * scale) as f32, (p[1] * scale) as f32);
            let lake = next_lake(&mut state.lake_cursor, editor, view);
            paint_region(painter, lake, fill, line, to_screen);
            return;
        }
        let radius = (radius * view.zoom / ppp) as f32;
        if sculpting {
            sculpt_ring(painter, pos, radius, erasing);
        } else {
            brush_ring(painter, pos, radius);
        }
    }
}

/// A region filled with `fill`, with a thin guide in `line` that follows its edge without
/// hiding it.
fn paint_region(
    painter: &egui::Painter,
    region: &MultiPolygon,
    fill: egui::Color32,
    line: egui::Color32,
    to_screen: impl Fn(Point) -> egui::Pos2,
) {
    painter.add(egui::Shape::mesh(region_mesh(region, fill, &to_screen)));
    let guide = egui::Stroke::new(1.0, line.gamma_multiply(0.7));
    for ring in region.0.iter().flat_map(|polygon| polygon.rings()) {
        let mut points: Vec<egui::Pos2> = ring.iter().map(|&p| to_screen(p)).collect();
        if let Some(&first) = points.first() {
            points.push(first);
        }
        painter.add(egui::Shape::line(points, guide));
    }
}

/// The Raise and Lower cursor: a dashed ring for the brush, a faint inner ring where it is
/// strongest, and `+` (Raise) or `−` (Lower) at the center.
fn sculpt_ring(painter: &egui::Painter, pos: egui::Pos2, radius: f32, lower: bool) {
    let dark = egui::Stroke::new(3.0, egui::Color32::from_black_alpha(140));
    let light = egui::Stroke::new(1.25, egui::Color32::WHITE);
    // About 6 points of dash and 4 of gap, whatever the size.
    let dashes = ((std::f32::consts::TAU * radius / 10.0).round() as usize).max(8);
    let arc = |from: f32, to: f32| -> Vec<egui::Pos2> {
        (0..=6)
            .map(|k| {
                let a = from + (to - from) * k as f32 / 6.0;
                pos + radius * egui::vec2(a.cos(), a.sin())
            })
            .collect()
    };
    for k in 0..dashes {
        let start = std::f32::consts::TAU * k as f32 / dashes as f32;
        let end = start + std::f32::consts::TAU * 0.6 / dashes as f32;
        painter.add(egui::Shape::line(arc(start, end), dark));
        painter.add(egui::Shape::line(arc(start, end), light));
    }
    // Where the falloff is still above a half: (1 − t²)² = ½ at t ≈ 0.54.
    let inner = radius * 0.54;
    if inner > 6.0 {
        painter.circle_stroke(
            pos,
            inner,
            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(70)),
        );
    }
    let arm = 4.0;
    let mut sign = vec![[pos - egui::vec2(arm, 0.0), pos + egui::vec2(arm, 0.0)]];
    if !lower {
        sign.push([pos - egui::vec2(0.0, arm), pos + egui::vec2(0.0, arm)]);
    }
    for stroke in [dark, light] {
        for segment in &sign {
            painter.line_segment(*segment, stroke);
        }
    }
}

/// The brush cursor: a white ring over a dark one, so it shows on any map color.
pub(super) fn brush_ring(painter: &egui::Painter, pos: egui::Pos2, radius: f32) {
    painter.circle_stroke(
        pos,
        radius,
        egui::Stroke::new(3.0, egui::Color32::from_black_alpha(140)),
    );
    painter.circle_stroke(pos, radius, egui::Stroke::new(1.25, egui::Color32::WHITE));
}

/// A filled region as an egui mesh in screen points. Holes stay open (even-odd).
pub(super) fn region_mesh(
    region: &MultiPolygon,
    color: egui::Color32,
    to_screen: impl Fn(Point) -> egui::Pos2,
) -> egui::Mesh {
    let mut builder = Path::builder();
    for ring in region.0.iter().flat_map(|polygon| polygon.rings()) {
        let mut points = ring.iter().map(|&p| {
            let screen = to_screen(p);
            point(screen.x, screen.y)
        });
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
    let options = FillOptions::tolerance(0.25).with_fill_rule(FillRule::EvenOdd);
    let tessellated = FillTessellator::new().tessellate_path(
        &builder.build(),
        &options,
        &mut BuffersBuilder::new(&mut buffers, |vertex: FillVertex| {
            let p = vertex.position();
            egui::pos2(p.x, p.y)
        }),
    );
    let mut mesh = egui::Mesh::default();
    if tessellated.is_ok() {
        mesh.indices = buffers.indices;
        mesh.vertices = buffers
            .vertices
            .into_iter()
            .map(|pos| egui::epaint::Vertex {
                pos,
                uv: egui::epaint::WHITE_UV,
                color,
            })
            .collect();
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::super::scatter::scatter_tool;
    use super::super::test_util::*;
    use super::*;

    #[test]
    fn a_land_brush_drag_is_one_undo_step_made_on_release() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        let before = editor.history_steps().1;
        land_brush(&mut editor, &view, &mut state, &press(100.0, 100.0), false);
        assert!(editor.gesture_open() && state.stroke.is_some());
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &drag_to(200.0, 150.0),
            false,
        );
        assert!(editor.gesture_open());
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &release(200.0, 150.0),
            false,
        );
        assert!(!editor.gesture_open() && state.stroke.is_none());
        assert_eq!(editor.undo_label(), Some("Paint Land"));
        assert_eq!(editor.history_steps().1, before + 1);
    }

    #[test]
    fn a_land_brush_click_paints_a_dab_in_one_frame() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        let before = editor.history_steps().1;
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &click_at(250.0, 250.0),
            false,
        );
        assert!(!editor.gesture_open() && state.stroke.is_none());
        assert_eq!(editor.undo_label(), Some("Paint Land"));
        assert_eq!(editor.history_steps().1, before + 1);
    }

    #[test]
    fn irregularity_shapes_land_strokes_and_zero_paints_them_round() {
        let outline = |irregularity: f64| {
            let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
            editor.land_settings_mut(false).irregularity = irregularity;
            paint_stroke(&mut editor, &view, &mut state, false);
            editor
                .map()
                .draw_order()
                .into_iter()
                .find_map(|id| match editor.map().node(id) {
                    Some(starscript_core::Node::Object(o)) => o.kind.geometry().cloned(),
                    _ => None,
                })
                .unwrap()
        };
        let points = [[100.0, 100.0], [150.0, 120.0], [200.0, 150.0]];
        let radius = crate::editor::DEFAULT_BRUSH_SIZE / 2.0;
        let round = land::brush_region(&points, radius, land::simplify_tolerance(radius, 1.0));
        assert_eq!(outline(0.0), round);
        assert_ne!(outline(crate::editor::DEFAULT_BRUSH_IRREGULARITY), round);
    }

    fn land_objects(editor: &Editor) -> usize {
        editor
            .map()
            .draw_order()
            .into_iter()
            .filter(|&id| {
                matches!(
                    editor.map().node(id),
                    Some(starscript_core::Node::Object(_))
                )
            })
            .count()
    }

    #[test]
    fn each_land_mode_keeps_its_own_size_and_irregularity() {
        let mut editor = land_editor();
        let default = *editor.land_settings(false);
        editor.land_settings_mut(true).size = 100.0;
        editor.land_settings_mut(true).irregularity = 0.5;
        assert_eq!(*editor.land_settings(false), default);
        editor.land_settings_mut(false).size = 10.0;
        assert_eq!(editor.land_settings(true).size, 100.0);
        assert_eq!(editor.land_settings(true).irregularity, 0.5);
        for (tool, erase) in [(ToolId::LandBrush, true), (ToolId::WaterBrush, true)] {
            *editor.brush_size_mut(tool, erase) = 77.0;
        }
        assert_eq!(editor.brush_size_of(ToolId::LandBrush, false), 10.0);
        assert_eq!(editor.brush_size_of(ToolId::WaterBrush, false), 48.0);
        assert_eq!(editor.brush_size_of(ToolId::WaterBrush, true), 77.0);
    }

    #[test]
    fn the_erase_modifier_uses_the_erase_modes_size() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        editor.active_tool = ToolId::LandBrush;
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &click_at(250.0, 250.0),
            false,
        );
        let before = land_objects(&editor);
        // The Erase mode's brush is tiny, so Alt-clicking the dab leaves most of it.
        editor.land_settings_mut(true).size = 2.0;
        let alt = CanvasFrame {
            alt: true,
            ..click_at(250.0, 250.0)
        };
        land_brush(&mut editor, &view, &mut state, &alt, false);
        assert_eq!(editor.undo_label(), Some("Erase Land"));
        assert_eq!(land_objects(&editor), before);
    }

    /// A Raise or Lower drag back and forth over (100, 300) to (300, 300), `passes` times.
    fn sculpt_drag(
        editor: &mut Editor,
        view: &View,
        state: &mut ToolState,
        passes: usize,
        alt: bool,
    ) {
        let with = |input: CanvasFrame| CanvasFrame { alt, ..input };
        land_brush(editor, view, state, &with(press(100.0, 300.0)), false);
        for pass in 0..passes {
            let (from, to) = if pass % 2 == 0 {
                (100.0, 300.0)
            } else {
                (300.0, 100.0)
            };
            for k in 1..=20 {
                let x = from + (to - from) * k as f32 / 20.0;
                land_brush(editor, view, state, &with(drag_to(x, 300.0)), false);
            }
        }
        let end = if passes.is_multiple_of(2) {
            100.0
        } else {
            300.0
        };
        land_brush(editor, view, state, &with(release(end, 300.0)), false);
    }

    #[test]
    fn a_raise_click_makes_a_speck_and_one_drag_is_one_undo_step() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        editor.active_tool = ToolId::LandBrush;
        editor.set_land_mode(crate::editor::LandMode::Raise);
        editor.sculpt_settings_mut(false).irregularity = 0.0;
        let before = editor.history_steps().1;
        // A click on open water makes a speck of land, as one Undo step.
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &click_at(200.0, 300.0),
            false,
        );
        assert!(!editor.gesture_open());
        assert_eq!(editor.undo_label(), Some("Raise Land"));
        assert_eq!(editor.history_steps().1, before + 1);
        assert_eq!(land_objects(&editor), 1);
        sculpt_drag(&mut editor, &view, &mut state, 1, false);
        assert!(!editor.gesture_open() && state.sculpt.is_none());
        assert_eq!(editor.undo_label(), Some("Raise Land"));
        assert_eq!(editor.history_steps().1, before + 2);
    }

    #[test]
    fn a_second_raise_click_grows_the_same_landmass_as_another_undo_step() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        editor.active_tool = ToolId::LandBrush;
        editor.set_land_mode(crate::editor::LandMode::Raise);
        editor.sculpt_settings_mut(false).irregularity = 0.0;
        let width = |editor: &Editor, id| match editor.map().node(id) {
            Some(starscript_core::Node::Object(o)) => o
                .kind
                .geometry()
                .and_then(MultiPolygon::bounds)
                .map(|b| b.width()),
            _ => None,
        };
        let before = editor.history_steps().1;
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &click_at(200.0, 300.0),
            false,
        );
        // The new Landmass is the Selection, so the next click builds on it.
        let [id] = editor.selection() else {
            panic!("the first click selects its Landmass");
        };
        let id = *id;
        let first = width(&editor, id).unwrap();
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &click_at(200.0, 300.0),
            false,
        );
        assert!(!editor.gesture_open() && state.sculpt.is_none());
        assert_eq!(editor.undo_label(), Some("Raise Land"));
        assert_eq!(editor.history_steps().1, before + 2);
        assert_eq!(land_objects(&editor), 1);
        assert_eq!(editor.selection(), [id]);
        assert!(width(&editor, id).unwrap() > first);
    }

    #[test]
    fn the_erase_modifier_switches_raise_and_lower() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        editor.active_tool = ToolId::LandBrush;
        editor.set_land_mode(crate::editor::LandMode::Raise);
        sculpt_drag(&mut editor, &view, &mut state, 6, false);
        assert_eq!(editor.undo_label(), Some("Raise Land"));
        sculpt_drag(&mut editor, &view, &mut state, 6, true);
        assert_eq!(editor.undo_label(), Some("Lower Land"));
        editor.set_land_mode(crate::editor::LandMode::Lower);
        sculpt_drag(&mut editor, &view, &mut state, 6, true);
        assert_eq!(editor.undo_label(), Some("Raise Land"));
    }

    #[test]
    fn a_sculpt_drag_previews_and_escape_drops_it() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        editor.active_tool = ToolId::LandBrush;
        editor.set_land_mode(crate::editor::LandMode::Raise);
        let before = editor.history_steps().1;
        land_brush(&mut editor, &view, &mut state, &press(100.0, 300.0), false);
        for k in 0..60 {
            let x = if (k / 20) % 2 == 0 {
                100.0 + 10.0 * (k % 20) as f32
            } else {
                300.0 - 10.0 * (k % 20) as f32
            };
            land_brush(&mut editor, &view, &mut state, &drag_to(x, 300.0), false);
        }
        let preview = state.sculpt.as_ref().and_then(|d| d.preview.as_ref());
        assert!(preview.is_some_and(|(_, area)| !area.is_empty()));
        assert!(editor.cancel_open_gesture());
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &drag_to(120.0, 300.0),
            false,
        );
        assert!(state.sculpt.is_none());
        assert_eq!(editor.history_steps().1, before);
    }

    #[test]
    fn raise_and_lower_keep_their_own_sizes() {
        let mut editor = land_editor();
        editor.active_tool = ToolId::LandBrush;
        editor.set_land_mode(crate::editor::LandMode::Raise);
        *editor.brush_size_mut(ToolId::LandBrush, true) = 300.0;
        assert_eq!(editor.sculpt_settings(true).size, 300.0);
        assert_eq!(
            editor.brush_size_of(ToolId::LandBrush, false),
            starscript_core::DEFAULT_SCULPT_SIZE
        );
        editor.set_land_mode(crate::editor::LandMode::Paint);
        assert_eq!(
            editor.brush_size_of(ToolId::LandBrush, true),
            crate::editor::DEFAULT_BRUSH_SIZE
        );
    }

    #[test]
    fn the_water_brush_paints_water() {
        let (mut editor, view, mut state) = (editor(), view(), ToolState::default());
        paint_stroke(&mut editor, &view, &mut state, true);
        assert_eq!(editor.undo_label(), Some("Paint Water"));
    }

    /// Every Lake's outline on the Map, in draw order.
    fn lakes(editor: &Editor) -> Vec<MultiPolygon> {
        editor
            .map()
            .draw_order()
            .into_iter()
            .filter_map(|id| match editor.map().node(id) {
                Some(starscript_core::Node::Object(o))
                    if matches!(o.kind, starscript_core::ObjectKind::Lake(_)) =>
                {
                    o.kind.geometry().cloned()
                }
                _ => None,
            })
            .collect()
    }

    fn water_click(editor: &mut Editor, state: &mut ToolState, x: f32, y: f32, alt: bool) {
        let input = CanvasFrame {
            alt,
            ..click_at(x, y)
        };
        land_brush(editor, &view(), state, &input, true);
    }

    fn water_radius(editor: &Editor) -> f64 {
        editor.brush_size_of(ToolId::WaterBrush, false) / 2.0
    }

    #[test]
    fn a_lake_brush_click_paints_the_lake_its_seed_shapes_then_moves_on() {
        let (mut editor, mut state) = (editor(), ToolState::default());
        editor.active_tool = ToolId::WaterBrush;
        let shape = editor.map().brush_settings.lake_shape();
        let radius = water_radius(&editor);
        water_click(&mut editor, &mut state, 250.0, 250.0, false);
        assert_eq!(editor.undo_label(), Some("Paint Water"));
        let expected = land::lake_region(
            &[[250.0, 250.0]],
            radius,
            land::simplify_tolerance(radius, 1.0),
            shape,
        );
        assert_eq!(lakes(&editor), vec![expected]);
        assert_ne!(editor.map().brush_settings.lake_shape().seed, shape.seed);
    }

    #[test]
    fn the_lake_brush_cursor_shows_the_lake_a_click_there_commits() {
        let (mut editor, mut state) = (editor(), ToolState::default());
        editor.active_tool = ToolId::WaterBrush;
        let cursor = next_lake(&mut state.lake_cursor, &editor, &view()).clone();
        assert!(!cursor.is_empty());
        let at = [250.0, 250.0];
        water_click(&mut editor, &mut state, 250.0, 250.0, false);
        let lakes = lakes(&editor);
        assert_eq!(lakes.len(), 1);
        assert_eq!(cursor.0.len(), lakes[0].0.len());
        for (a, b) in cursor.0.iter().zip(&lakes[0].0) {
            let (a, b): (Vec<_>, Vec<_>) = (a.rings().collect(), b.rings().collect());
            assert_eq!(a.len(), b.len());
            for (ring, committed) in a.iter().zip(&b) {
                assert_eq!(ring.len(), committed.len());
                for (p, q) in ring.iter().zip(committed.iter()) {
                    assert!(
                        (p[0] + at[0] - q[0]).abs() < 1e-6 && (p[1] + at[1] - q[1]).abs() < 1e-6,
                        "{p:?} was committed at {q:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_lake_brush_cursor_retraces_when_the_seed_or_a_setting_changes() {
        let (mut editor, view) = (editor(), view());
        let mut cache = None;
        let first = next_lake(&mut cache, &editor, &view).clone();
        assert_eq!(next_lake(&mut cache, &editor, &view), &first);
        editor.brush_settings_mut().roll_lake_seed();
        let rolled = next_lake(&mut cache, &editor, &view).clone();
        assert_ne!(rolled, first);
        editor.brush_settings_mut().water_irregularity = 0.0;
        let round = next_lake(&mut cache, &editor, &view).clone();
        let radius = water_radius(&editor);
        let tolerance = land::simplify_tolerance(radius, 1.0);
        assert_eq!(round, land::brush_region(&[[0.0, 0.0]], radius, tolerance));
        *editor.brush_size_mut(ToolId::WaterBrush, false) = 100.0;
        let bigger = next_lake(&mut cache, &editor, &view).clone();
        assert_eq!(
            bigger,
            land::brush_region(&[[0.0, 0.0]], 50.0, land::simplify_tolerance(50.0, 1.0))
        );
    }

    #[test]
    fn escape_and_erasing_leave_the_lake_brush_seed() {
        let (mut editor, view, mut state) = (editor(), view(), ToolState::default());
        editor.active_tool = ToolId::WaterBrush;
        let seed = editor.map().brush_settings.water_seed;
        land_brush(&mut editor, &view, &mut state, &press(100.0, 100.0), true);
        assert!(editor.cancel_open_gesture());
        land_brush(&mut editor, &view, &mut state, &drag_to(200.0, 150.0), true);
        land_brush(&mut editor, &view, &mut state, &release(200.0, 150.0), true);
        assert_eq!(editor.history_steps().1, 0);
        assert_eq!(editor.map().brush_settings.water_seed, seed);
        // An erase that meets no Lake changes nothing; one that does is "Erase Water".
        water_click(&mut editor, &mut state, 250.0, 250.0, true);
        assert_eq!(editor.map().brush_settings.water_seed, seed);
        water_click(&mut editor, &mut state, 250.0, 250.0, false);
        let seed = editor.map().brush_settings.water_seed;
        water_click(&mut editor, &mut state, 250.0, 250.0, true);
        assert_eq!(editor.undo_label(), Some("Erase Water"));
        assert_eq!(editor.map().brush_settings.water_seed, seed);
    }

    #[test]
    fn a_lake_brush_drag_is_one_undo_step_covering_press_and_release() {
        let (mut editor, view, mut state) = (editor(), view(), ToolState::default());
        editor.active_tool = ToolId::WaterBrush;
        land_brush(&mut editor, &view, &mut state, &press(100.0, 200.0), true);
        for k in 1..=20 {
            let x = 100.0 + 10.0 * k as f32;
            land_brush(&mut editor, &view, &mut state, &drag_to(x, 200.0), true);
        }
        assert!(state.stroke.as_ref().is_some_and(|s| s.preview.is_some()));
        land_brush(&mut editor, &view, &mut state, &release(300.0, 200.0), true);
        assert_eq!(editor.undo_label(), Some("Paint Water"));
        assert_eq!(editor.history_steps().1, 1);
        let lakes = lakes(&editor);
        assert_eq!(lakes.len(), 1);
        assert!(lakes[0].contains([100.0, 200.0]) && lakes[0].contains([300.0, 200.0]));
    }

    #[test]
    fn with_no_irregularity_the_lake_brush_paints_round() {
        let (mut editor, mut state) = (editor(), ToolState::default());
        editor.active_tool = ToolId::WaterBrush;
        editor.brush_settings_mut().water_irregularity = 0.0;
        let radius = water_radius(&editor);
        water_click(&mut editor, &mut state, 250.0, 250.0, false);
        let round = land::brush_region(
            &[[250.0, 250.0]],
            radius,
            land::simplify_tolerance(radius, 1.0),
        );
        assert_eq!(lakes(&editor), vec![round]);
    }

    #[test]
    fn a_water_brush_stroke_away_from_the_selected_lake_adds_to_it() {
        let (mut editor, mut state) = (editor(), ToolState::default());
        editor.active_tool = ToolId::WaterBrush;
        water_click(&mut editor, &mut state, 100.0, 100.0, false);
        assert_eq!(lakes(&editor).len(), 1);
        // The new Lake is selected; a click overlapping it merges into it.
        water_click(&mut editor, &mut state, 110.0, 100.0, false);
        assert_eq!(lakes(&editor).len(), 1);
        // A click far from it adds a second part to the same Lake (#1005).
        water_click(&mut editor, &mut state, 400.0, 400.0, false);
        let lakes = lakes(&editor);
        assert_eq!(lakes.len(), 1);
        // Its parts reach out to the far click (droplets may add more parts).
        let bounds = lakes[0].bounds().unwrap();
        assert!(bounds.min[0] < 150.0 && bounds.max[0] > 350.0, "{bounds:?}");
        assert_eq!(editor.history_steps().1, 3);
        // With nothing selected, a click away from it makes a new Lake, which is selected.
        editor.select(Vec::new());
        water_click(&mut editor, &mut state, 250.0, 100.0, false);
        assert_eq!(self::lakes(&editor).len(), 2);
        assert_eq!(
            editor.water_brush_target(),
            editor.selection().first().copied()
        );
        assert!(editor.water_brush_target().is_some());
    }

    #[test]
    fn a_water_brush_erase_cuts_a_river_in_one_undo_step() {
        use starscript_core::{Command, Id, Node, ObjectKind, River, RiverPoint};
        let (mut editor, mut state) = (editor(), ToolState::default());
        let river = Id::new();
        editor
            .run(Command::CreateRiver {
                id: river,
                parent: None,
                index: None,
                river: Box::new(
                    River::new(vec![
                        RiverPoint::new([50.0, 250.0], 6.0),
                        RiverPoint::new([450.0, 250.0], 6.0),
                    ])
                    .with_meander(0.0),
                ),
            })
            .unwrap();
        editor.select(Vec::new());
        editor.active_tool = ToolId::WaterBrush;
        editor.set_water_mode(crate::editor::WaterMode::Erase);
        let steps = editor.history_steps().1;
        water_click(&mut editor, &mut state, 250.0, 250.0, false);
        assert_eq!(editor.history_steps().1, steps + 1);
        assert_eq!(editor.undo_label(), Some("Erase Water"));
        let rivers = editor
            .map()
            .draw_order()
            .into_iter()
            .filter(|&id| {
                matches!(editor.map().node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::River(_)))
            })
            .count();
        assert_eq!(rivers, 2, "the click cuts the River in two");
        editor.undo();
        assert!(editor.map().node(river).is_some());
    }

    #[test]
    fn the_erase_modifier_flips_the_land_brush_to_erasing() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        paint_stroke(&mut editor, &view, &mut state, false);
        let erase = |input: CanvasFrame| CanvasFrame { alt: true, ..input };
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &erase(press(120.0, 110.0)),
            false,
        );
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &erase(drag_to(180.0, 140.0)),
            false,
        );
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &erase(release(180.0, 140.0)),
            false,
        );
        assert_eq!(editor.undo_label(), Some("Erase Land"));
    }

    #[test]
    fn escape_mid_stroke_drops_the_land_brush_stroke() {
        let (mut editor, view, mut state) = (editor(), view(), ToolState::default());
        land_brush(&mut editor, &view, &mut state, &press(100.0, 100.0), false);
        assert!(editor.cancel_open_gesture());
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &drag_to(200.0, 150.0),
            false,
        );
        assert!(state.stroke.is_none());
        land_brush(
            &mut editor,
            &view,
            &mut state,
            &release(200.0, 150.0),
            false,
        );
        assert!(!editor.gesture_open());
        assert_eq!(editor.history_steps().1, 0);
    }

    #[test]
    fn switching_tools_mid_stroke_rolls_the_land_brush_back() {
        let (mut editor, view, mut state) = (editor(), view(), ToolState::default());
        editor.active_tool = ToolId::LandBrush;
        land_brush(&mut editor, &view, &mut state, &press(100.0, 100.0), false);
        assert!(editor.gesture_open());
        editor.active_tool = ToolId::Select;
        state.drop_held_for_other_tool(&mut editor);
        assert!(!editor.gesture_open());
        assert_eq!(editor.history_steps().1, 0);
    }

    #[test]
    fn the_brush_and_scatter_cursors_are_a_crosshair_over_the_canvas() {
        let (mut editor, view, mut state) = (editor(), view(), ToolState::default());
        let over = Some(egui::CursorIcon::Crosshair);
        assert_eq!(
            land_brush(&mut editor, &view, &mut state, &hovering(), false),
            over
        );
        assert_eq!(
            scatter_tool(&mut editor, &view, &mut state, &hovering(), false),
            over
        );
        assert_eq!(
            land_brush(&mut editor, &view, &mut state, &input(), false),
            None
        );
        assert_eq!(
            scatter_tool(&mut editor, &view, &mut state, &input(), true),
            None
        );
    }
}
