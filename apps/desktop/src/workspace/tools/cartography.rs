//! The Cartography tool (#1194): Windroses and Scale bars. In Select mode a click selects one,
//! and a drag on its box, a handle or the knob moves, resizes or turns it through the Select
//! tool's drags. Windrose and Scale Bar modes place them (#1198).

use eframe::egui;
use starscript_core::{MAX_SCALE_BAR_SIZE, MAX_WINDROSE_SIZE, MIN_WINDROSE_SIZE, Point};
use starscript_core::{Path, ScaleBar, Windrose};
use starscript_render::View;

use super::drag::{follow_drag, grip_cursor, grip_under, start_drag};
use super::{CanvasFrame, ToolState, shown_knobs};
use crate::editor::{CartographyMode, Editor};
use crate::handles::Bounds;

/// The smallest height a resize leaves a Scale bar, in Canvas units.
const MIN_SCALE_BAR_HEIGHT: f64 = 0.5;

/// What a drag does to a Windrose, Scale bar or Path.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Motion {
    /// Moves it by this many Canvas units.
    Move(Point),
    /// Scales it by `scale` about the Canvas point `fixed`.
    Scale { scale: f64, fixed: Point },
    /// Turns it clockwise by `degrees` about the Canvas point `center`.
    Rotate { degrees: f64, center: Point },
}

impl Motion {
    /// Where `point` goes.
    fn place(self, point: Point) -> Point {
        match self {
            Motion::Move(delta) => [point[0] + delta[0], point[1] + delta[1]],
            Motion::Scale { scale, fixed } => [
                fixed[0] + (point[0] - fixed[0]) * scale,
                fixed[1] + (point[1] - fixed[1]) * scale,
            ],
            Motion::Rotate { degrees, center } => {
                let (sin, cos) = degrees.to_radians().sin_cos();
                let [dx, dy] = [point[0] - center[0], point[1] - center[1]];
                [
                    center[0] + dx * cos - dy * sin,
                    center[1] + dx * sin + dy * cos,
                ]
            }
        }
    }

    /// How far it turns things, in degrees clockwise.
    fn degrees(self) -> f64 {
        match self {
            Motion::Rotate { degrees, .. } => degrees,
            _ => 0.0,
        }
    }

    /// How much it scales things.
    fn scale(self) -> f64 {
        match self {
            Motion::Scale { scale, .. } => scale,
            _ => 1.0,
        }
    }
}

/// `windrose` after `motion`: its center moves, a resize scales its size, a turn adds to its
/// rotation.
pub(super) fn moved_windrose(windrose: &Windrose, motion: &Motion) -> Windrose {
    Windrose {
        center: motion.place(windrose.center),
        size: (windrose.size * motion.scale()).clamp(MIN_WINDROSE_SIZE, MAX_WINDROSE_SIZE),
        rotation: (windrose.rotation + motion.degrees()).rem_euclid(360.0),
        ..windrose.clone()
    }
}

/// `bar` after `motion`: its `0` end moves, a resize scales its height (its length follows
/// the Map's scale, so it stays), a turn adds to its rotation. A resize moves the `0` end only
/// across the bar, so the bar never slides along its length.
pub(super) fn moved_scale_bar(bar: &ScaleBar, motion: &Motion) -> ScaleBar {
    let position = match *motion {
        Motion::Scale { scale, fixed } => {
            // Across the bar: its frame's `y` axis, turned with it.
            let (sin, cos) = bar.rotation.to_radians().sin_cos();
            let across = [-sin, cos];
            let offset =
                (bar.position[0] - fixed[0]) * across[0] + (bar.position[1] - fixed[1]) * across[1];
            let shift = offset * (scale - 1.0);
            [
                bar.position[0] + across[0] * shift,
                bar.position[1] + across[1] * shift,
            ]
        }
        _ => motion.place(bar.position),
    };
    ScaleBar {
        position,
        height: (bar.height * motion.scale()).clamp(MIN_SCALE_BAR_HEIGHT, MAX_SCALE_BAR_SIZE),
        rotation: (bar.rotation + motion.degrees()).rem_euclid(360.0),
        ..bar.clone()
    }
}

/// `path` after `motion`: each of its points moves, scales or turns; its width stays.
pub(super) fn moved_path(path: &Path, motion: &Motion) -> Path {
    let mut moved = path.clone();
    for point in &mut moved.points {
        point.position = motion.place(point.position);
    }
    moved
}

/// The Cartography tool: Select mode selects and drags, the others place.
pub(super) fn cartography_tool(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    match editor.cartography_mode {
        CartographyMode::Select => select_mode(editor, view, state, input),
        CartographyMode::Windrose | CartographyMode::ScaleBar => place_mode(editor, view, input),
    }
}

/// Windrose and Scale Bar modes: a click places one with the panel's settings and selects it.
fn place_mode(editor: &mut Editor, view: &View, input: &CanvasFrame) -> Option<egui::CursorIcon> {
    if input.clicked
        && let Some(pos) = input.pointer_pos
    {
        let point = input.canvas_point(view, pos);
        if editor.cartography_mode == CartographyMode::Windrose {
            editor.place_windrose(point);
        } else {
            editor.place_scale_bar(point);
        }
    }
    input.hovered.then_some(egui::CursorIcon::Crosshair)
}

/// Select mode: a click selects the Windrose or Scale bar under the pointer, or on empty
/// Canvas clears the Selection. A drag inside the box or on a handle or knob moves, resizes
/// or turns the selection as one Undo step, through the Select tool's drags; a drag that
/// starts on an unselected Windrose or Scale bar selects it and moves it.
fn select_mode(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    let bounds = Bounds::of_selection(editor);
    let knobs = shown_knobs(editor, input.show_bounds);
    let grip_at = |pos: egui::Pos2| grip_under(bounds, knobs, view, input, pos);
    let cursor = grip_cursor(state, input, &grip_at);
    if input.drag_started
        && !editor.gesture_open()
        && let Some(pos) = input.press_origin
    {
        let point = input.canvas_point(view, pos);
        let grip = grip_at(pos);
        if grip.is_some() || bounds.is_some_and(|b| b.contains(point)) {
            start_drag(editor, state, bounds, grip, point, false);
        } else if let Some(id) = editor.pick_cartography(point) {
            editor.pick_selection(vec![id]);
            let bounds = Bounds::of_selection(editor);
            start_drag(editor, state, bounds, None, point, false);
        }
    }
    follow_drag(editor, view, state, input);
    if input.clicked
        && let Some(pos) = input.pointer_pos
    {
        let hit = editor.pick_cartography(input.canvas_point(view, pos));
        editor.pick_selection(hit.into_iter().collect());
    }
    cursor
}

#[cfg(test)]
mod tests {
    use super::super::test_util::*;
    use super::super::{ToolId, frame_input};
    use super::*;
    use starscript_core::{Command, Id};

    /// The Cartography tool in Select mode, over a Map with a Windrose of size 20 at
    /// (100, 100) and a 100-mile Scale bar from (200, 300), 100 units long at the Map's scale.
    fn cartography() -> (Editor, View, ToolState, Id, Id) {
        let mut editor = editor();
        let (rose, bar) = (Id::new(), Id::new());
        editor
            .run(Command::CreateWindrose {
                id: rose,
                parent: None,
                index: None,
                windrose: Box::new(Windrose::new([100.0, 100.0], 20.0, 8)),
            })
            .unwrap();
        editor
            .run(Command::CreateScaleBar {
                id: bar,
                parent: None,
                index: None,
                scale_bar: Box::new(ScaleBar {
                    position: [200.0, 300.0],
                    ..ScaleBar::default()
                }),
            })
            .unwrap();
        editor.select(Vec::new());
        editor.active_tool = ToolId::Cartography;
        (editor, view(), ToolState::default(), rose, bar)
    }

    fn windrose(editor: &Editor, id: Id) -> Windrose {
        editor.windrose(id).cloned().unwrap()
    }

    fn scale_bar(editor: &Editor, id: Id) -> ScaleBar {
        editor.scale_bar(id).cloned().unwrap()
    }

    #[test]
    fn a_click_selects_a_windrose_or_scale_bar_and_empty_canvas_clears() {
        let (mut editor, view, mut state, rose, bar) = cartography();
        frame_input(
            &mut editor,
            &mut view.clone(),
            &mut state,
            &click(105.0, 95.0),
        );
        assert_eq!(editor.selection(), [rose]);
        frame_input(
            &mut editor,
            &mut view.clone(),
            &mut state,
            &click(250.0, 300.0),
        );
        assert_eq!(editor.selection(), [bar]);
        frame_input(
            &mut editor,
            &mut view.clone(),
            &mut state,
            &click(450.0, 450.0),
        );
        assert!(editor.selection().is_empty());
    }

    #[test]
    fn select_mode_keeps_only_windroses_and_scale_bars_selected() {
        let (mut editor, mut view, mut state, rose, _) = cartography();
        let label = Id::new();
        editor
            .run(Command::CreateLabel {
                id: label,
                parent: None,
                index: None,
                label: Box::new(starscript_core::Label {
                    text: "Isle".into(),
                    ..starscript_core::Label::default()
                }),
            })
            .unwrap();
        editor.select(vec![label, rose]);
        frame_input(&mut editor, &mut view, &mut state, &input());
        assert_eq!(editor.selection(), [rose]);
    }

    #[test]
    fn dragging_a_windrose_moves_it_through_set_windrose_as_one_undo_step() {
        let (mut editor, mut view, mut state, rose, _) = cartography();
        let steps = editor.history_steps().1;
        frame_input(&mut editor, &mut view, &mut state, &press(100.0, 100.0));
        frame_input(&mut editor, &mut view, &mut state, &drag_to(120.0, 110.0));
        frame_input(&mut editor, &mut view, &mut state, &drag_to(150.0, 130.0));
        frame_input(&mut editor, &mut view, &mut state, &release(150.0, 130.0));
        assert_eq!(editor.selection(), [rose]);
        assert_eq!(windrose(&editor, rose).center, [150.0, 130.0]);
        assert_eq!(editor.history_steps().1, steps + 1);
        assert!(!editor.gesture_open());
        editor.undo();
        assert_eq!(windrose(&editor, rose).center, [100.0, 100.0]);
    }

    #[test]
    fn a_corner_handle_resizes_a_windrose_and_the_knob_turns_it() {
        let (mut editor, mut view, mut state, rose, _) = cartography();
        editor.select(vec![rose]);
        // The box runs from (80, 80) to (120, 120); dragging its bottom-right corner out by
        // 40 doubles it about the top-left corner.
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &bounds_on(press(120.0, 120.0)),
        );
        frame_input(&mut editor, &mut view, &mut state, &drag_to(160.0, 160.0));
        frame_input(&mut editor, &mut view, &mut state, &release(160.0, 160.0));
        let resized = windrose(&editor, rose);
        assert_eq!(resized.size, 40.0);
        assert_eq!(resized.center, [120.0, 120.0]);
        // The knob is 20 points above the top edge's middle, at (120, 60); dragging it to the
        // right of the center turns the Windrose a quarter turn clockwise.
        let steps = editor.history_steps().1;
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &bounds_on(press(120.0, 60.0)),
        );
        frame_input(&mut editor, &mut view, &mut state, &drag_to(200.0, 120.0));
        frame_input(&mut editor, &mut view, &mut state, &release(200.0, 120.0));
        let turned = windrose(&editor, rose);
        assert!((turned.rotation - 90.0).abs() < 1e-9, "{}", turned.rotation);
        assert_eq!(editor.history_steps().1, steps + 1);
    }

    #[test]
    fn dragging_a_scale_bar_moves_resizes_and_turns_it_through_set_scale_bar() {
        let (mut editor, mut view, mut state, _, bar) = cartography();
        frame_input(&mut editor, &mut view, &mut state, &press(250.0, 300.0));
        frame_input(&mut editor, &mut view, &mut state, &drag_to(260.0, 320.0));
        frame_input(&mut editor, &mut view, &mut state, &release(260.0, 320.0));
        assert_eq!(scale_bar(&editor, bar).position, [210.0, 320.0]);
        // One Undo step, named for the drag.
        assert_eq!(editor.undo_label(), Some("Move"));
        let before = scale_bar(&editor, bar);
        let corners = editor.cartography_corners(bar).unwrap();
        let bounds = Bounds::around(&corners).unwrap();
        let corner = bounds.max;
        let grow = [corner[0] as f32, corner[1] as f32];
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &bounds_on(press(grow[0], grow[1])),
        );
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &drag_to(grow[0] + 100.0, grow[1] + 40.0),
        );
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &release(grow[0] + 100.0, grow[1] + 40.0),
        );
        let resized = scale_bar(&editor, bar);
        assert!(resized.height > before.height);
        assert_eq!(
            resized.length, before.length,
            "the length follows the Map's scale"
        );
        // The knob hangs 20 points above the middle of the box's top edge.
        let bounds = Bounds::around(&editor.cartography_corners(bar).unwrap()).unwrap();
        let knob = [bounds.center()[0] as f32, bounds.min[1] as f32 - 20.0];
        let center = bounds.center();
        let right = [center[0] as f32 + 200.0, center[1] as f32];
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &bounds_on(press(knob[0], knob[1])),
        );
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &drag_to(right[0], right[1]),
        );
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &release(right[0], right[1]),
        );
        let turned = scale_bar(&editor, bar);
        assert!((turned.rotation - 90.0).abs() < 1e-6, "{}", turned.rotation);
    }

    #[test]
    fn the_select_tool_picks_and_moves_windroses_and_scale_bars_too() {
        let (mut editor, mut view, mut state, rose, bar) = cartography();
        editor.active_tool = ToolId::Select;
        frame_input(&mut editor, &mut view, &mut state, &click(250.0, 300.0));
        assert_eq!(editor.selection(), [bar]);
        frame_input(&mut editor, &mut view, &mut state, &press(100.0, 100.0));
        frame_input(&mut editor, &mut view, &mut state, &drag_to(90.0, 120.0));
        frame_input(&mut editor, &mut view, &mut state, &release(90.0, 120.0));
        assert_eq!(editor.selection(), [rose]);
        assert_eq!(windrose(&editor, rose).center, [90.0, 120.0]);
        assert_eq!(editor.undo_label(), Some("Move"));
        // Both turn with the rotate knob.
        editor.select(vec![rose, bar]);
        assert!(super::super::selection_knobs(&editor).rotate);
    }

    #[test]
    fn in_windrose_mode_a_click_places_one_with_the_panels_settings_and_selects_it() {
        let mut editor = land_editor();
        let group = editor.active_group().unwrap();
        editor.active_tool = ToolId::Cartography;
        editor.cartography_mode = CartographyMode::Windrose;
        editor.cartography_windrose.size = 60.0;
        editor.cartography_windrose.points = 16;
        let (mut view, mut state) = (view(), ToolState::default());
        let steps = editor.history_steps().1;
        frame_input(&mut editor, &mut view, &mut state, &click(120.0, 80.0));
        let &[id] = editor.selection() else {
            panic!("one Windrose is selected");
        };
        let placed = windrose(&editor, id);
        assert_eq!(placed.center, [120.0, 80.0]);
        assert_eq!((placed.size, placed.points), (60.0, 16));
        assert_eq!(editor.map().parent(id), Some(group));
        assert_eq!(editor.history_steps().1, steps + 1);
        assert_eq!(editor.undo_label(), Some("Add Windrose"));
        editor.undo();
        assert!(editor.windrose(id).is_none());
    }

    #[test]
    fn in_scale_bar_mode_a_click_places_one_centered_on_it_and_selects_it() {
        let mut editor = land_editor();
        let group = editor.active_group().unwrap();
        editor.active_tool = ToolId::Cartography;
        editor.cartography_mode = CartographyMode::ScaleBar;
        // 50 miles is 50 units at the Map's scale of a mile per unit.
        editor.cartography_scale_bar.length = 50.0;
        let (mut view, mut state) = (view(), ToolState::default());
        let steps = editor.history_steps().1;
        frame_input(&mut editor, &mut view, &mut state, &click(200.0, 100.0));
        let &[id] = editor.selection() else {
            panic!("one Scale bar is selected");
        };
        let placed = scale_bar(&editor, id);
        assert_eq!(placed.position, [175.0, 100.0]);
        assert_eq!(placed.length, 50.0);
        assert_eq!(editor.history_steps().1, steps + 1);
        assert_eq!(editor.map().parent(id), Some(group));
        assert_eq!(editor.undo_label(), Some("Add Scale Bar"));
        editor.undo();
        assert!(editor.scale_bar(id).is_none());
    }

    #[test]
    fn moves_resizes_and_turns_change_only_what_they_should() {
        let rose = Windrose::new([10.0, 0.0], 20.0, 8);
        let moved = moved_windrose(&rose, &Motion::Move([5.0, 5.0]));
        assert_eq!((moved.center, moved.size), ([15.0, 5.0], 20.0));
        let scaled = moved_windrose(
            &rose,
            &Motion::Scale {
                scale: 2.0,
                fixed: [0.0, 0.0],
            },
        );
        assert_eq!((scaled.center, scaled.size), ([20.0, 0.0], 40.0));
        let turned = moved_windrose(
            &rose,
            &Motion::Rotate {
                degrees: 90.0,
                center: [0.0, 0.0],
            },
        );
        assert!((turned.center[0]).abs() < 1e-9 && (turned.center[1] - 10.0).abs() < 1e-9);
        assert_eq!(turned.rotation, 90.0);
        let bar = ScaleBar::default();
        let taller = moved_scale_bar(
            &bar,
            &Motion::Scale {
                scale: 2.0,
                fixed: [0.0, 0.0],
            },
        );
        assert_eq!((taller.height, taller.length), (24.0, bar.length));
        // Growing about a point past the bar's far end moves it only across, never along.
        let from_the_end = moved_scale_bar(
            &ScaleBar {
                position: [200.0, 300.0],
                ..ScaleBar::default()
            },
            &Motion::Scale {
                scale: 1.5,
                fixed: [300.0, 310.0],
            },
        );
        assert_eq!(from_the_end.position, [200.0, 295.0]);
        let tiny = moved_windrose(
            &rose,
            &Motion::Scale {
                scale: 0.0,
                fixed: [0.0, 0.0],
            },
        );
        assert_eq!(tiny.size, MIN_WINDROSE_SIZE, "never below a valid size");
    }
}
