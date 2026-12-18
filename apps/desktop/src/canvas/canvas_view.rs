//! The Canvas panel: hosts `render`'s offscreen Canvas inside egui's frame, with pan and
//! zoom-at-cursor.

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};
use starscript_core::{Command, Node, ResolvedLabel};
use starscript_render::{
    CanvasRenderer, CanvasScene, ExportError, ExportJob, ExportStep, GpuCapabilities, LabelLayout,
    Presenter, Quality, RgbaImage, SpriteStore, Suitability, TessellationCache, View,
    render_to_image,
};

use crate::canvas_controls::{self, BannerAction};
use crate::editor::Editor;
use crate::handles::{self, Bounds};
use crate::tessellation::BackgroundTessellation;
use crate::tools::{self, ToolId, ToolState};
use crate::zoom::{self, FRAME_MARGIN as FIT_MARGIN, MAX_ZOOM, MIN_ZOOM, Zoom};

/// How long the view must hold still, in seconds, before a pan or zoom counts as finished and
/// the Canvas redraws at full quality.
const GESTURE_SETTLE: f64 = 0.15;

/// How far the wheel scrolls, in points, for one notch: one River seed along.
const RIVER_WHEEL_NOTCH: f32 = 40.0;

/// GPU state shared with egui's renderer, created once at startup.
struct CanvasResources {
    renderer: CanvasRenderer,
    presenter: Presenter,
}

/// How eframe opens the GPU device: as eframe does by default (wgpu's default limits, with
/// 2D textures up to 8192 px), but with the adapter's `max_buffer_size` instead of wgpu's
/// 256 MiB, which the merged vertices of a large Map pass (issue #678).
pub fn wgpu_options() -> egui_wgpu::WgpuConfiguration {
    let device_descriptor = std::sync::Arc::new(|adapter: &wgpu::Adapter| {
        let base = if adapter.get_info().backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::default()
        };
        wgpu::DeviceDescriptor {
            label: Some("egui wgpu device"),
            required_limits: starscript_render::device_limits(
                adapter,
                wgpu::Limits {
                    max_texture_dimension_2d: 8192,
                    ..base
                },
            ),
            ..Default::default()
        }
    });
    egui_wgpu::WgpuConfiguration {
        wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(egui_wgpu::WgpuSetupCreateNew {
            device_descriptor,
            ..egui_wgpu::WgpuSetupCreateNew::without_display_handle()
        }),
        ..Default::default()
    }
}

/// Creates the Canvas renderer on egui's device, drawing Stamps from `sprites`, and hands it to
/// egui's callback resources. Returns false, leaving the Canvas as a placeholder, when the
/// adapter is below the hardware floor. Called once per run, so a software-adapter warning
/// shows once.
pub(crate) fn install(render_state: &egui_wgpu::RenderState, sprites: SpriteStore) -> bool {
    let capabilities = GpuCapabilities::query(&render_state.adapter, &render_state.device);
    match capabilities.suitability() {
        Suitability::Ok => {}
        Suitability::SoftwareWarning(message) => eprintln!("Warning: {message}"),
        Suitability::BelowFloor(message) => {
            eprintln!("Error: {message}");
            return false;
        }
    }
    let mut renderer = CanvasRenderer::new(&render_state.device, capabilities);
    renderer.set_sprites(sprites);
    // eframe draws egui without MSAA; the Canvas does its own multisampling offscreen.
    let presenter = Presenter::new(&render_state.device, render_state.target_format, 1);
    // Each tab brings its own tessellation cache, which the renderer switches to when it draws.
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(CanvasResources {
            renderer,
            presenter,
        });
    true
}

/// Renders the whole Canvas, `longest_side` pixels on its longer side, as for the preview
/// stored in a Map file. Uses the same renderer as the screen.
pub(crate) fn render_whole_canvas(
    render_state: &egui_wgpu::RenderState,
    editor: &mut Editor,
    cache: Option<&TessellationCache>,
    longest_side: u32,
) -> Option<RgbaImage> {
    let mut egui_renderer = render_state.renderer.write();
    let resources = egui_renderer
        .callback_resources
        .get_mut::<CanvasResources>()?;
    if let Some(cache) = cache {
        resources.renderer.use_tessellation_cache(cache);
    }
    let mut scene = CanvasScene::new(editor.map().canvas()).with_content(editor.map_content());
    // The preview is of the Canvas alone, so off-Canvas Objects stay out of it.
    scene.off_canvas_objects = false;
    let view = View::whole_canvas_at(scene.canvas_origin, scene.canvas_size, longest_side);
    // A failed readback leaves the Map without a preview rather than crashing.
    render_to_image(
        &render_state.device,
        &render_state.queue,
        &mut resources.renderer,
        &scene,
        &view,
    )
    .ok()
}

/// Advances `job` by one step on the same renderer as the screen. `None` without a GPU.
pub(crate) fn step_export(
    render_state: &egui_wgpu::RenderState,
    editor: &mut Editor,
    cache: Option<&TessellationCache>,
    job: &mut ExportJob,
) -> Option<Result<ExportStep, ExportError>> {
    let mut egui_renderer = render_state.renderer.write();
    let resources = egui_renderer
        .callback_resources
        .get_mut::<CanvasResources>()?;
    if let Some(cache) = cache {
        resources.renderer.use_tessellation_cache(cache);
    }
    Some(editor.step_export(
        job,
        &render_state.device,
        &render_state.queue,
        &mut resources.renderer,
    ))
}

/// The selection's box and its knobs, drawn only with the Layers panel's Show bounds toggle on
/// and outside node editing. Under the Select tool (or the Land Brush's Select mode) the box has
/// the selection's handles, which a Pinned or Locked selection doesn't have; under any other tool,
/// or for a selected Group, it is a plain outline around the selection, Groups included. The selection itself survives
/// the toggle and other tools; it just isn't painted.
fn drawn_bounds(editor: &mut Editor, show_bounds: bool) -> Option<(Bounds, handles::Knobs)> {
    if !show_bounds || editor.node_edit().is_some() || editor.wizard_previewing() {
        return None;
    }
    if editor.selects() {
        let knobs = tools::selection_knobs(editor);
        if let Some(bounds) = Bounds::of_selection(editor) {
            return Some((bounds, knobs));
        }
    }
    let ids = editor.selection().to_vec();
    // Only where things are: no handles to grab, so the tool is unchanged.
    let plain = handles::Knobs {
        plain: true,
        ..handles::Knobs::default()
    };
    Bounds::of_nodes(editor, &ids).map(|bounds| (bounds, plain))
}

/// Gives `view` a new target size, keeping the Canvas point at the middle of the target where
/// it is, so the Map does not jump when a panel opens, closes or resizes beside it.
fn resize_keeping_center(view: &mut View, size: [u32; 2]) {
    if view.size == size {
        return;
    }
    let center = view.to_canvas([f64::from(view.size[0]) / 2.0, f64::from(view.size[1]) / 2.0]);
    view.size = size;
    view.origin = [
        center[0] - f64::from(size[0]) / (2.0 * view.zoom),
        center[1] - f64::from(size[1]) / (2.0 * view.zoom),
    ];
}

pub(crate) struct CanvasView {
    /// `None` until the first frame, which fits the Canvas to the panel.
    view: Option<View>,
    /// False without a wgpu device (as in UI tests); the Canvas is then a flat placeholder.
    gpu: bool,
    /// The tessellated Objects of this tab's Map, kept while another tab is shown.
    cache: Option<TessellationCache>,
    /// Tessellates Objects on a thread of its own after a Map opens.
    tessellation: BackgroundTessellation,
    tools: ToolState,
    /// Where the panel was last drawn, in points, and the pixels per point then.
    panel: Option<(egui::Rect, f64)>,
    /// The origin and zoom of the last frame, to tell when the view moves.
    last_view: Option<([f64; 2], f64)>,
    /// Until this time (egui's clock, in seconds) a pan or zoom is still in progress.
    gesture_until: f64,
    /// A zoom asked for by a shortcut, applied on the next frame.
    pending_zoom: Option<Zoom>,
    /// The zoom menu's percentage text.
    zoom_field: String,
    /// Where the right-click that opened the Canvas menu landed, in Canvas units: Paste puts
    /// the pasted items' middle there.
    menu_point: Option<[f64; 2]>,
}

impl CanvasView {
    /// `cache` is this tab's tessellation cache; `None` without a wgpu device.
    pub(crate) fn new(cache: Option<TessellationCache>) -> Self {
        Self {
            view: None,
            gpu: cache.is_some(),
            cache: cache.clone(),
            tessellation: BackgroundTessellation::new(cache),
            tools: ToolState::default(),
            panel: None,
            last_view: None,
            gesture_until: 0.0,
            pending_zoom: None,
            zoom_field: String::new(),
            menu_point: None,
        }
    }

    /// Zooms on the next frame, as from a shortcut.
    pub(crate) fn request_zoom(&mut self, zoom: Zoom) {
        self.pending_zoom = Some(zoom);
    }

    /// This tab's tessellation cache; `None` without a wgpu device.
    pub(crate) fn cache(&self) -> Option<&TessellationCache> {
        self.cache.as_ref()
    }

    /// Whether a Label's text box is open.
    pub(crate) fn editing_text(&self) -> bool {
        self.tools.editing.is_some()
    }

    /// The one selected Label whose text Enter would open, with the Select tool: none with no
    /// Label, or several Objects, selected, while nodes are edited, or while a text is open.
    pub(crate) fn label_to_edit(&self, editor: &Editor) -> Option<starscript_core::Id> {
        if editor.active_tool != tools::ToolId::Select
            || editor.node_edit().is_some()
            || self.tools.editing.is_some()
        {
            return None;
        }
        let &[id] = editor.selection() else {
            return None;
        };
        editor.label(id).is_some().then_some(id)
    }

    /// Opens the Label `id`'s text for typing on the Canvas, as one "Edit Label" Undo step.
    pub(crate) fn edit_label_text(&mut self, editor: &mut Editor, id: starscript_core::Id) {
        self.tools.edit_text(editor, id);
    }

    /// The screen position of a Canvas point, as last drawn.
    pub(crate) fn to_screen(&self, point: [f64; 2]) -> Option<egui::Pos2> {
        let (rect, ppp) = self.panel?;
        Some(handles::to_screen(
            self.view.as_ref()?,
            rect.min,
            ppp,
            point,
        ))
    }

    /// The Canvas point under `pointer` (screen points), when it is over the Canvas as last
    /// drawn.
    pub(crate) fn canvas_point(&self, pointer: egui::Pos2) -> Option<[f64; 2]> {
        let (rect, ppp) = self.panel?;
        if !rect.contains(pointer) {
            return None;
        }
        let local = pointer - rect.min;
        Some(
            self.view?
                .to_canvas([f64::from(local.x) * ppp, f64::from(local.y) * ppp]),
        )
    }

    /// Where Paste puts the middle of what it pastes: the Canvas point under `pointer` (the
    /// last cursor position) when it is over the Canvas, else the middle of what is visible.
    /// Uses this tab's own zoom and pan.
    pub(crate) fn paste_point(&self, pointer: Option<egui::Pos2>) -> Option<[f64; 2]> {
        pointer
            .and_then(|pointer| self.canvas_point(pointer))
            .or_else(|| {
                self.view
                    .as_ref()
                    .map(|view| view.to_canvas(zoom::center(view)))
            })
    }

    /// Zoom as a share of 1:1, in points rather than physical pixels.
    pub(crate) fn zoom(&self, pixels_per_point: f64) -> Option<f64> {
        self.view.map(|view| view.zoom / pixels_per_point)
    }

    /// Shift and the wheel over the Canvas with the Water Brush in River mode: other bends instead of a zoom.
    /// Some platforms turn a shifted wheel sideways, so either direction counts, one seed per
    /// notch. Returns whether the wheel was the River's.
    fn river_wheel(
        tools: &mut ToolState,
        ui: &egui::Ui,
        response: &egui::Response,
        editor: &mut Editor,
    ) -> bool {
        if !editor.drawing_river() || !response.hovered() || !ui.input(|i| i.modifiers.shift) {
            return false;
        }
        let notches: f32 = ui.input(|i| {
            i.raw
                .events
                .iter()
                .map(|event| match event {
                    egui::Event::MouseWheel { unit, delta, .. } => {
                        let along = delta.x + delta.y;
                        match unit {
                            egui::MouseWheelUnit::Point => along / RIVER_WHEEL_NOTCH,
                            egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => along,
                        }
                    }
                    _ => 0.0,
                })
                .sum()
        });
        tools.wheel_river_seed(editor, notches);
        true
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, editor: &mut Editor, show_bounds: bool) {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let size = [
            (f64::from(rect.width()) * ppp).round().max(1.0) as u32,
            (f64::from(rect.height()) * ppp).round().max(1.0) as u32,
        ];
        let view = self.view.get_or_insert_with(|| {
            let canvas = &editor.map().canvas();
            let canvas = [f64::from(canvas.width), f64::from(canvas.height)];
            View::fit_at(editor.map().canvas().origin, canvas, size, FIT_MARGIN * ppp)
        });
        resize_keeping_center(view, size);

        // Before the tools, so a click on the control is not also a click on the Canvas.
        let requested = canvas_controls::zoom_control(
            ui.ctx(),
            rect,
            view.zoom / ppp * 100.0,
            !editor.selection().is_empty(),
            &mut self.zoom_field,
        )
        .or(self.pending_zoom.take());
        if let Some(requested) = requested {
            let canvas = &editor.map().canvas();
            let canvas = [f64::from(canvas.width), f64::from(canvas.height)];
            let bounds = if requested == Zoom::Selection {
                Bounds::of_selection(editor)
            } else {
                None
            };
            zoom::apply(view, requested, ppp, canvas, bounds);
        }

        tools::canvas_input(editor, view, &mut self.tools, &response, ppp, show_bounds);
        Self::context_menu(&mut self.menu_point, &response, editor, view, rect, ppp);
        if !Self::river_wheel(&mut self.tools, ui, &response, editor)
            && let Some(pointer) = response.hover_pos()
        {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = f64::from(pinch) * (f64::from(scroll) / 200.0).exp();
            let factor = (view.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM) / view.zoom;
            if factor != 1.0 {
                let local = pointer - rect.min;
                view.zoom_at([f64::from(local.x) * ppp, f64::from(local.y) * ppp], factor);
            }
        }

        let view = *view;
        self.panel = Some((rect, ppp));
        // While the view is moving, draw without Shore effects; once it has held still, ask
        // for one more frame, which draws everything.
        let now = ui.input(|i| i.time);
        if self
            .last_view
            .is_some_and(|last| last != (view.origin, view.zoom))
        {
            self.gesture_until = now + GESTURE_SETTLE;
        }
        self.last_view = Some((view.origin, view.zoom));
        let quality = if now < self.gesture_until {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(
                    self.gesture_until - now,
                ));
            Quality::Interactive
        } else {
            Quality::Full
        };
        // After input, so this frame shows this frame's edits.
        editor.set_view_area(view.visible_area());
        let scene = CanvasScene::for_map(editor.map())
            .with_content(editor.scene_content())
            .with_quality(quality);
        let painter = ui.painter_at(rect);
        if self.gpu {
            // Before the callback is queued, so this frame already leaves out Objects that
            // the worker has yet to finish.
            let ctx = ui.ctx().clone();
            self.tessellation
                .update(&scene.content, editor.outlines_rebuilding(), move || {
                    ctx.request_repaint()
                });
            painter.add(egui_wgpu::Callback::new_paint_callback(
                rect,
                CanvasCallback {
                    cache: self.cache.clone(),
                    scene,
                    view,
                    ctx: ui.ctx().clone(),
                },
            ));
        } else {
            paint_placeholder(&painter, rect, &scene, &view, ppp);
        }
        let select = tools::selection_mode(editor).color(crate::theme::palette(ui.ctx()));
        if let Some((bounds, knobs)) = drawn_bounds(editor, show_bounds) {
            handles::paint(&painter, &bounds, &view, rect.min, ppp, knobs, select);
        }
        // The Artboard tool names the boards itself, in the color of the selection.
        if editor.active_tool != tools::ToolId::Canvas {
            paint_board_labels(
                &painter,
                editor.map(),
                &view,
                rect.min,
                ppp,
                crate::theme::palette(ui.ctx()).text_secondary,
            );
        }
        paint_missing_names(&painter, editor, &view, rect.min, ppp);
        tools::paint_overlay(
            &painter,
            editor,
            &view,
            &mut self.tools,
            rect.min,
            response.hover_pos(),
            ppp,
        );
        if let Some(text) = self.tools.canvas_hud(editor)
            && let Some(pointer) = ui.input(|i| i.pointer.latest_pos())
        {
            let palette = crate::theme::palette(ui.ctx());
            egui::Area::new(egui::Id::unique("canvas_hud"))
                .order(egui::Order::Tooltip)
                .interactable(false)
                .fixed_pos(pointer + egui::vec2(14.0, 14.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(palette.bg_raised)
                        .stroke(egui::Stroke::new(1.0, palette.border_strong))
                        .corner_radius(crate::theme::RADIUS_BUTTON)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(text)
                                        .size(crate::theme::CAPTION)
                                        .color(palette.text_primary),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            );
                        });
                });
        }
        self.node_banner(ui, editor, rect);
        self.text_box(ui, editor, &view, rect.min, ppp, show_bounds);
    }

    /// The right-click menu of the Select tool. A right-click on something not yet selected
    /// selects it first; the items are the Edit menu's Commands, nothing more.
    fn context_menu(
        menu_point: &mut Option<[f64; 2]>,
        response: &egui::Response,
        editor: &mut Editor,
        view: &View,
        rect: egui::Rect,
        ppp: f64,
    ) {
        if !editor.has_canvas_menu() {
            return;
        }
        if response.secondary_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let local = pos - rect.min;
            let point = view.to_canvas([f64::from(local.x) * ppp, f64::from(local.y) * ppp]);
            *menu_point = Some(point);
            if let Some(id) = editor.pick(point)
                && !editor.is_selected(id)
            {
                editor.select(vec![id]);
            }
        }
        let at = *menu_point;
        response.context_menu(|ui| {
            let has_selection = !editor.selection().is_empty();
            if ui
                .add_enabled(has_selection, egui::Button::new("Copy"))
                .clicked()
            {
                editor.copy_selection();
                ui.close();
            }
            if ui
                .add_enabled(has_selection, egui::Button::new("Cut"))
                .clicked()
            {
                editor.cut_selection();
                ui.close();
            }
            if ui
                .add_enabled(editor.has_clipboard(), egui::Button::new("Paste"))
                .clicked()
            {
                let center = at.unwrap_or_else(|| view.to_canvas(zoom::center(view)));
                editor.paste(center);
                ui.close();
            }
            let single = match editor.selection() {
                [id] => Some(*id),
                _ => None,
            };
            if ui
                .add_enabled(single.is_some(), egui::Button::new("Rename"))
                .clicked()
                && let Some(id) = single
            {
                editor.request_rename(id);
                ui.close();
            }
            let (locked, pinned, blocked) = {
                let map = editor.map();
                let ids = editor.selection();
                (
                    !ids.is_empty() && ids.iter().all(|&id| map.node(id).is_some_and(Node::locked)),
                    !ids.is_empty()
                        && ids.iter().all(
                            |&id| matches!(map.node(id), Some(Node::Object(o)) if o.move_locked),
                        ),
                    ids.iter().any(|&id| map.is_locked(id)),
                )
            };
            if ui
                .add_enabled(
                    has_selection,
                    egui::Button::new(if locked { "Unlock" } else { "Lock" }),
                )
                .clicked()
            {
                editor.set_selection_locked(!locked);
                ui.close();
            }
            let pin = if pinned {
                "Unpin from Canvas"
            } else {
                "Pin to Canvas"
            };
            if ui
                .add_enabled(has_selection && !blocked, egui::Button::new(pin))
                .on_disabled_hover_text("Select something unlocked first")
                .clicked()
            {
                editor.set_selection_pinned(!pinned);
                ui.close();
            }
            if ui
                .add_enabled(has_selection, egui::Button::new("Group"))
                .clicked()
            {
                editor.group_selection();
                ui.close();
            }
            if editor.can_select_same_asset() && ui.button("Select Same Asset").clicked() {
                editor.select_same_asset();
                ui.close();
            }
            ui.separator();
            for (label, how) in ARRANGE_ITEMS {
                if ui
                    .add_enabled(editor.can_arrange(how), egui::Button::new(label))
                    .clicked()
                {
                    editor.arrange_selection(how);
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .add_enabled(has_selection, egui::Button::new("Delete"))
                .clicked()
            {
                editor.delete_selection();
                ui.close();
            }
        });
    }

    /// The banner shown while nodes are edited. Cancel drops a gesture in progress or else
    /// leaves node editing, as Escape does; Done leaves it, as Return does.
    fn node_banner(&mut self, ui: &egui::Ui, editor: &mut Editor, rect: egui::Rect) {
        if editor.active_tool != ToolId::Select {
            return;
        }
        let Some(edit) = editor.node_edit() else {
            return;
        };
        let selected = edit.nodes.len();
        let total = editor.edited_shape().iter().sum();
        match canvas_controls::node_banner(ui.ctx(), rect, selected, total) {
            Some(BannerAction::Cancel) => {
                if !editor.cancel_open_gesture() {
                    editor.leave_node_edit();
                }
                self.tools.clear_node_gestures(editor);
            }
            Some(BannerAction::Done) => {
                editor.leave_node_edit();
                self.tools.clear_node_gestures(editor);
            }
            None => {}
        }
    }

    /// Edits a Label's text where it is: the Label's own render shows the text, and an
    /// invisible editor takes the typing while the caret and selection are drawn over the
    /// glyphs, along the curve for a Label with an arch. Clicking away or Escape commits; emptying the text deletes the
    /// Label. The Select tool's handles keep working throughout while Show bounds is on.
    fn text_box(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        view: &View,
        origin: egui::Pos2,
        ppp: f64,
        show_bounds: bool,
    ) {
        let dragging = self.tools.dragging();
        let Some(editing) = &mut self.tools.editing else {
            return;
        };
        let id = editing.id;
        let (Some((shown, layout)), Some(label)) =
            (editor.label_layout(id), editor.label(id).cloned())
        else {
            // Undone or deleted meanwhile.
            if let Some(editing) = self.tools.editing.take() {
                editing.finish(editor);
            }
            return;
        };
        let Some(bounds) = Bounds::around(&layout.corners(&shown)) else {
            return;
        };
        let text_id = egui::Id::unique("label_text").with(id);
        let mut output = None;
        let keep = in_place_pointer(
            ui.ctx(),
            editor,
            editing,
            (&shown, &layout),
            (view, origin, ppp),
            (text_id, dragging, show_bounds),
        );
        let top_left = handles::to_screen(view, origin, ppp, bounds.min);
        let width = (bounds.max[0] - bounds.min[0]) * view.zoom / ppp;
        egui::Area::new(egui::Id::unique("label_text_box"))
            .fixed_pos(top_left)
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                // Nothing of the editor shows: the Label's render is the text.
                let visuals = ui.visuals_mut();
                visuals.text_cursor.stroke = egui::Stroke::NONE;
                visuals.selection.bg_fill = egui::Color32::TRANSPARENT;
                visuals.selection.stroke = egui::Stroke::NONE;
                output = Some(
                    egui::TextEdit::multiline(&mut editing.text)
                        .id(text_id)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .text_color(egui::Color32::TRANSPARENT)
                        .desired_rows(1)
                        .desired_width((width as f32).max(8.0))
                        .show(ui),
                );
            });
        let Some(mut output) = output else { return };
        if let Some(range) = output.cursor_range {
            paint_caret(ui.ctx(), (&shown, &layout), range, (view, origin, ppp));
        }
        let response = output
            .response
            .response
            .clone()
            .accessible_name("Label text");
        if editing.just_opened {
            // A new Area's first frame only sizes it, so keep asking until the box has the
            // keyboard, then select the text so typing replaces it.
            if response.has_focus() {
                editing.just_opened = false;
                output
                    .state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::select_all(&output.galley)));
                output.state.store(ui.ctx(), text_id);
            } else {
                response.request_focus();
            }
            ui.ctx().request_repaint();
            return;
        }
        if response.changed() && !editing.text.is_empty() && editing.text != label.text {
            let text = editing.text.clone();
            editing.run(
                editor,
                Command::SetLabel {
                    id,
                    label: Box::new(starscript_core::Label { text, ..label }),
                },
            );
        }
        if keep {
            // A handle or the text itself was pressed: the editor keeps the keyboard.
            ui.ctx().memory_mut(|m| m.request_focus(text_id));
        } else if response.lost_focus() {
            if editing.text.is_empty() {
                editing.run(editor, Command::Delete { ids: vec![id] });
                editor.select(Vec::new());
            }
            if let Some(editing) = self.tools.editing.take() {
                editing.finish(editor);
            }
        }
    }
}

/// What the pointer does while a Label's text is edited in place. A press on a handle (only
/// drawn, so only there, with Show bounds on) commits the text typed so far, so the handle's drag is its own Undo step, and a press on the
/// text puts the caret there. Both, and a drag of the selection, keep the keyboard in the
/// editor, which is what the return value says.
fn in_place_pointer(
    ctx: &egui::Context,
    editor: &mut Editor,
    editing: &mut tools::TextEditing,
    (shown, layout): (&ResolvedLabel, &LabelLayout),
    (view, origin, ppp): (&View, egui::Pos2, f64),
    (text_id, dragging, show_bounds): (egui::Id, bool, bool),
) -> bool {
    let pressed = ctx
        .input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.interact_pos())
        })
        .flatten();
    let Some(pos) = pressed else {
        return dragging;
    };
    let on_handle = tools::shown_knobs(editor, show_bounds).is_some_and(|knobs| {
        Bounds::of_selection(editor)
            .is_some_and(|b| handles::hit(&b, view, origin, ppp, pos, knobs).is_some())
    });
    if on_handle {
        editing.commit(editor);
        return true;
    }
    let point = [
        f64::from(pos.x - origin.x) * ppp / view.zoom + view.origin[0],
        f64::from(pos.y - origin.y) * ppp / view.zoom + view.origin[1],
    ];
    if !layout.contains(shown, point) {
        return dragging;
    }
    if let Some(index) = layout.nearest_index(shown, point) {
        let mut state = egui::TextEdit::load_state(ctx, text_id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(index),
            )));
        state.store(ctx, text_id);
    }
    true
}

/// Draws the caret and the selected text of a Label edited in place, on its own glyphs.
fn paint_caret(
    ctx: &egui::Context,
    (shown, layout): (&ResolvedLabel, &LabelLayout),
    range: egui::text::CCursorRange,
    (view, origin, ppp): (&View, egui::Pos2, f64),
) {
    let select = crate::theme::palette(ctx).select;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("label_caret"),
    ));
    let to = |point: [f64; 2]| handles::to_screen(view, origin, ppp, point);
    let (primary, secondary) = (range.primary.index.into(), range.secondary.index.into());
    for quad in layout.selection(shown, primary, secondary) {
        painter.add(egui::Shape::convex_polygon(
            quad.map(to).to_vec(),
            select.gamma_multiply(0.35),
            egui::Stroke::NONE,
        ));
    }
    if let Some([top, bottom]) = layout.caret(shown, primary) {
        painter.line_segment([to(top), to(bottom)], egui::Stroke::new(1.5, select));
    }
}

/// Names each board above its top-left corner, once the Map has more than the Canvas.
fn paint_board_labels(
    painter: &egui::Painter,
    map: &starscript_core::Map,
    view: &View,
    origin: egui::Pos2,
    ppp: f64,
    color: egui::Color32,
) {
    if map.boards().len() < 2 {
        return;
    }
    for board in map.boards() {
        let Some(label) = map.board_label(board.id) else {
            continue;
        };
        let corner = handles::to_screen(view, origin, ppp, board.canvas.origin);
        painter.text(
            corner - egui::vec2(0.0, 4.0),
            egui::Align2::LEFT_BOTTOM,
            label,
            egui::FontId::proportional(12.0),
            color,
        );
    }
}

/// Writes the Asset's name on the box drawn for each Stamp whose Asset is not installed.
fn paint_missing_names(
    painter: &egui::Painter,
    editor: &Editor,
    view: &View,
    origin: egui::Pos2,
    ppp: f64,
) {
    for (position, scale, name) in editor.missing_stamps() {
        let center = handles::to_screen(view, origin, ppp, position);
        let width = (starscript_render::PLACEHOLDER_SIZE[0] * scale * view.zoom / ppp) as f32;
        let galley = painter.layout(
            name,
            egui::FontId::proportional(11.0),
            egui::Color32::from_gray(40),
            width.max(1.0),
        );
        painter.galley(center - galley.size() / 2.0, galley, egui::Color32::BLACK);
    }
}

/// The off-Canvas and a flat Canvas, for when there is no GPU to render with.
fn paint_placeholder(
    painter: &egui::Painter,
    rect: egui::Rect,
    scene: &CanvasScene,
    view: &View,
    ppp: f64,
) {
    let color = |c: starscript_render::Color| egui::Color32::from_rgb(c.r, c.g, c.b);
    painter.rect_filled(rect, 0.0, color(scene.off_canvas));
    let corner = |p: [f64; 2]| {
        rect.min
            + egui::vec2(
                ((p[0] - view.origin[0]) * view.zoom / ppp) as f32,
                ((p[1] - view.origin[1]) * view.zoom / ppp) as f32,
            )
    };
    let canvas = egui::Rect::from_two_pos(
        corner(scene.canvas_origin),
        corner([
            scene.canvas_origin[0] + scene.canvas_size[0],
            scene.canvas_origin[1] + scene.canvas_size[1],
        ]),
    );
    painter.rect_filled(canvas, 0.0, color(scene.backdrop.water));
    for board in &scene.art_boards {
        let area = egui::Rect::from_two_pos(
            corner(board.origin),
            corner([
                board.origin[0] + board.size[0],
                board.origin[1] + board.size[1],
            ]),
        );
        painter.rect_filled(area, 0.0, color(board.backdrop.water));
    }
}

struct CanvasCallback {
    /// The shown tab's cache, which the renderer draws from this frame.
    cache: Option<TessellationCache>,
    scene: CanvasScene,
    view: View,
    /// Asked for another frame when this one left finished results to apply.
    ctx: egui::Context,
}

impl egui_wgpu::CallbackTrait for CanvasCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        // Installed at startup; without it there is nothing to draw with.
        let Some(CanvasResources {
            renderer,
            presenter,
        }) = resources.get_mut::<CanvasResources>()
        else {
            return Vec::new();
        };
        if let Some(cache) = &self.cache {
            renderer.use_tessellation_cache(cache);
        }
        let texture = renderer.render(device, queue, encoder, &self.scene, &self.view);
        presenter.set_source(device, texture);
        if renderer.apply_pending() {
            self.ctx.request_repaint();
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(resources) = resources.get::<CanvasResources>() {
            resources.presenter.draw(pass);
        }
    }
}

/// The arrange items of the right-click menus.
pub(crate) const ARRANGE_ITEMS: [(&str, crate::editor::Arrange); 4] = [
    ("Bring Forward", crate::editor::Arrange::Forward),
    ("Send Backward", crate::editor::Arrange::Backward),
    ("Bring to Front", crate::editor::Arrange::Front),
    ("Send to Back", crate::editor::Arrange::Back),
];

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// Issue #678: the app's device asks for the adapter's `max_buffer_size` and keeps
    /// eframe's 8192 px textures. Without an adapter there is nothing to check.
    #[test]
    fn the_app_device_takes_the_adapters_buffer_limit() {
        let Ok(headless) = starscript_render::Headless::new(false) else {
            return;
        };
        let egui_wgpu::WgpuSetup::CreateNew(setup) = wgpu_options().wgpu_setup else {
            panic!("the app creates its own device");
        };
        let limits = (setup.device_descriptor)(&headless.adapter).required_limits;
        assert_eq!(
            limits.max_buffer_size,
            headless.adapter.limits().max_buffer_size
        );
        assert_eq!(limits.max_texture_dimension_2d, 8192);
    }
    use crate::editor::DrawMode;
    use starscript_core::{Canvas, DistanceUnit, Id, Map, MultiPolygon, NodeRef, Polygon, Scale};

    fn center(view: &View) -> [f64; 2] {
        view.to_canvas([f64::from(view.size[0]) / 2.0, f64::from(view.size[1]) / 2.0])
    }

    #[test]
    fn the_canvas_center_is_unchanged_when_the_layers_panel_collapses() {
        let ppp = 2.0;
        let window = 1440.0_f32;
        let mut shell = crate::shell::Shell::default();
        shell.set_layers_collapsed(false);
        let width_with = shell.layout(window).canvas_width(window);
        let mut collapsed = shell.clone();
        collapsed.set_layers_collapsed(true);
        let width_without = collapsed.layout(window).canvas_width(window);
        assert_ne!(width_with, width_without);

        let pixels = |points: f32| (f64::from(points) * ppp) as u32;
        let mut view = View::fit([4096.0, 3072.0], [pixels(width_with), 1200], 64.0);
        view.zoom_at([300.0, 200.0], 2.5);
        let before = center(&view);
        resize_keeping_center(&mut view, [pixels(width_without), 1200]);
        let after = center(&view);
        assert!((before[0] - after[0]).abs() < 1e-9 && (before[1] - after[1]).abs() < 1e-9);
        assert_eq!(view.size[0], pixels(width_without));
    }

    /// A Map with `outer` holding an empty Group and a Group `inner` with two islands.
    fn nested_groups() -> (Editor, Id, Id, [Id; 2]) {
        let mut editor = Editor::new(Map::new(Canvas::new(
            200,
            200,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let outer = editor.new_empty_group().unwrap();
        let empty = editor.new_empty_group().unwrap();
        let inner = editor.new_empty_group().unwrap();
        let square = |x: f64| {
            MultiPolygon(vec![Polygon {
                exterior: vec![[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 10.0], [x, 10.0]],
                holes: Vec::new(),
            }])
        };
        let islands = [Id::new(), Id::new()];
        for (id, x) in islands.into_iter().zip([0.0, 50.0]) {
            assert!(
                editor
                    .run(starscript_core::Command::CreateLandmass {
                        id,
                        parent: Some(inner),
                        index: None,
                        geometry: square(x),
                        fill: None,
                    })
                    .is_ok()
            );
        }
        assert!(
            editor
                .run(starscript_core::Command::Move {
                    id: inner,
                    parent: Some(outer),
                    index: 0,
                })
                .is_ok()
        );
        (editor, outer, empty, islands)
    }

    #[test]
    fn show_bounds_draws_the_box_of_the_selection_with_any_tool() {
        let (mut editor, _, _, [a, _]) = nested_groups();
        editor.select(vec![a]);
        editor.active_tool = tools::ToolId::LandBrush;
        assert!(drawn_bounds(&mut editor, false).is_none());
        let drawn = drawn_bounds(&mut editor, true).map(|(bounds, _)| bounds);
        assert_eq!(drawn, Bounds::of_ids(&mut editor, &[a]));
        assert!(drawn.is_some());
        editor.select(Vec::new());
        assert!(drawn_bounds(&mut editor, true).is_none());
    }

    #[test]
    fn a_groups_box_is_the_union_of_what_is_inside_through_nested_groups() {
        let (mut editor, outer, empty, [a, b]) = nested_groups();
        editor.select(vec![outer]);
        let union = Bounds::of_ids(&mut editor, &[a, b]);
        let drawn = drawn_bounds(&mut editor, true).map(|(bounds, _)| bounds);
        assert_eq!(drawn, union);
        let union = union.unwrap();
        assert_eq!((union.min, union.max), ([0.0, 0.0], [60.0, 10.0]));
        editor.select(vec![empty]);
        assert!(drawn_bounds(&mut editor, true).is_none());
    }

    /// The tools of the table below: the Select tool, the Land Brush in Select mode, and tools
    /// that don't select. The flag says whether the tool selects.
    fn set_tool(editor: &mut Editor, case: usize) -> bool {
        let (tool, mode, selects) = match case {
            0 => (tools::ToolId::Select, DrawMode::Brush, true),
            1 => (tools::ToolId::LandBrush, DrawMode::Select, true),
            2 => (tools::ToolId::LandBrush, DrawMode::Brush, false),
            3 => (tools::ToolId::Stamp, DrawMode::Brush, false),
            _ => (tools::ToolId::Pan, DrawMode::Brush, false),
        };
        editor.active_tool = tool;
        editor.draw_mode = mode;
        selects
    }

    /// Issue #1002: the Show bounds toggle alone draws the box. Off, nothing is drawn, whatever
    /// the tool and the selection's Pin and Lock; on, the box has resize handles only under a
    /// tool that selects and only while the selection is neither Pinned nor Locked.
    #[test]
    fn the_box_is_drawn_only_with_show_bounds_on() {
        let (mut editor, outer, _, [a, _]) = nested_groups();
        let p = &crate::theme::Palette::DARK;
        for case in 0..5 {
            for (pinned, locked) in [(false, false), (true, false), (false, true)] {
                editor.select(vec![a]);
                editor.set_selection_pinned(pinned);
                editor.set_selection_locked(locked);
                let selects = set_tool(&mut editor, case);
                let at = format!("tool {case}, pinned {pinned}, locked {locked}");
                assert!(drawn_bounds(&mut editor, false).is_none(), "{at}");
                let Some((_, knobs)) = drawn_bounds(&mut editor, true) else {
                    panic!("no box: {at}");
                };
                let free = !pinned && !locked;
                assert_eq!(knobs.plain, !(selects && free), "{at}");
                let color = tools::selection_mode(&editor).color(p);
                let expected = if locked {
                    p.locked
                } else if pinned {
                    p.pinned
                } else {
                    p.select
                };
                assert_eq!(color, expected, "{at}");
                // A Group's row draws nothing while off either.
                editor.select(vec![outer]);
                assert!(drawn_bounds(&mut editor, false).is_none(), "{at}");
                assert!(drawn_bounds(&mut editor, true).is_some(), "{at}");
                editor.select(vec![a]);
                editor.set_selection_pinned(false);
                editor.set_selection_locked(false);
            }
        }
    }

    /// A Canvas view and an Editor holding one square Lake in node-edit mode with its
    /// first node selected.
    fn harness() -> Harness<'static, (CanvasView, Editor)> {
        let mut editor = Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let group = editor.new_empty_group().unwrap();
        let id = Id::new();
        editor
            .run(Command::CreateLake {
                id,
                parent: Some(group),
                index: None,
                geometry: MultiPolygon(vec![Polygon {
                    exterior: vec![[10.0, 10.0], [60.0, 10.0], [60.0, 60.0], [10.0, 60.0]],
                    holes: Vec::new(),
                }]),
                fill: None,
            })
            .unwrap();
        assert!(editor.enter_node_edit(id));
        editor.select_nodes(vec![NodeRef {
            part: 0,
            ring: 0,
            index: 0,
        }]);
        let mut harness = Harness::new_ui_state(
            |ui, (view, editor)| view.show(ui, editor, false),
            (CanvasView::new(None), editor),
        );
        harness.run();
        harness
    }

    #[test]
    fn the_banner_counts_the_selected_nodes() {
        let harness = harness();
        harness.get_by_label("Editing points · 1 of 4 selected");
    }

    #[test]
    fn done_leaves_node_edit() {
        let mut harness = harness();
        harness.get_by_label("Done").click();
        harness.run();
        assert!(harness.state().1.node_edit().is_none());
        assert!(harness.query_by_label("Done").is_none());
    }

    #[test]
    fn cancel_drops_a_gesture_then_leaves_node_edit() {
        let mut harness = harness();
        let gesture = harness.state_mut().1.begin_gesture("Move Points");
        harness.get_by_label("Cancel").click();
        harness.run();
        // The button rolled it back, so the token is stale.
        assert!(!harness.state_mut().1.cancel_gesture(gesture));
        assert!(!harness.state().1.gesture_open());
        assert!(harness.state().1.node_edit().is_some());
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.state().1.node_edit().is_none());
    }

    #[test]
    fn overlays_do_not_change_what_an_export_draws() {
        // Selection, handles and the node-edit banner are egui shapes over the Canvas; the
        // scene an export renders is built from the Map alone and stays the same build.
        let mut harness = harness();
        let editing = harness.state_mut().1.scene_content();
        harness.state_mut().1.leave_node_edit();
        harness.state_mut().1.select(Vec::new());
        harness.run();
        let plain = harness.state_mut().1.scene_content();
        assert_eq!(format!("{editing:?}"), format!("{plain:?}"));
    }

    #[test]
    fn the_zoom_buttons_step_the_zoom() {
        let mut harness = harness();
        let before = harness.state().0.view.unwrap().zoom;
        harness.get_by_label("+").click();
        harness.run();
        let after = harness.state().0.view.unwrap().zoom;
        assert!((after / before - zoom::STEP).abs() < 1e-9);
        harness.get_by_label("−").click();
        harness.run();
        assert!((harness.state().0.view.unwrap().zoom - before).abs() < 1e-9);
    }
}
