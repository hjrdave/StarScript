//! A Path's settings (issue 1206, mock-up in #1205): the Style heading, the style gallery
//! (Road, Trail, Sea Route, Border), Customize Style with Pattern, Width and Color, then the
//! Closed switch.
//!
//! The Style sections edit a [`PathStyle`] value and say what changed, so the same sections can
//! edit the selected Paths here (through `SetPathStyle`, one Undo step per change) or, in the
//! Path tool, the style for the next Path.

use eframe::egui;
use starscript_core::{
    Color, Command, Id, MAX_PATH_WIDTH, MIN_PATH_WIDTH, Map, Node, ObjectKind, Path, PathPattern,
    PathPoint, PathStyle, Point,
};

use super::PropertiesPanel;
use super::map::{color_row, merge_edits};
use super::shore_presets::{thumbnail_button_with, thumbnail_grid};
use crate::editor::Editor;
use crate::layer_tree::node_name;
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec};
use crate::theme;

const PATTERNS: [(PathPattern, &str); 4] = [
    (PathPattern::Solid, "Solid"),
    (PathPattern::Dashed, "Dashed"),
    (PathPattern::Dotted, "Dotted"),
    (PathPattern::Double, "Double"),
];

/// The Closed switch's name.
const CLOSED: &str = "Closed (joins the last point to the first)";

/// The paper the style thumbnails are drawn on.
const THUMBNAIL_PAPER: Color = Color::rgb(0xde, 0xd4, 0xbc);

/// The box, in Canvas units, the sample line of a thumbnail is drawn in, width to height. A
/// style's width is drawn in these units, so a wider style draws a thicker line.
const THUMBNAIL_BOX: [f64; 2] = [60.0, 45.0];

/// The points of the sample line a thumbnail draws, in [`THUMBNAIL_BOX`] units.
const THUMBNAIL_LINE: [Point; 4] = [[6.0, 32.0], [20.0, 16.0], [37.0, 28.0], [54.0, 12.0]];

/// A selected Path: its id and its content.
pub(super) struct Member {
    id: Id,
    path: Path,
}

/// The selected Paths, or `None` unless `ids` is not empty and every one is a Path.
pub(super) fn paths(map: &Map, ids: &[Id]) -> Option<Vec<Member>> {
    if ids.is_empty() {
        return None;
    }
    ids.iter()
        .map(|&id| match map.node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::Path(path) => Some(Member {
                    id,
                    path: (**path).clone(),
                }),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// What the Style sections did this frame.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct PathStyleEdit {
    /// How the value changed: one Undo step per click, typed value or drag.
    pub(super) edit: Edit,
    /// The whole style was replaced (a preset picked, or the reset), not one field changed.
    pub(super) whole: bool,
    /// The Customize fields set this frame.
    pub(super) fields: Fields,
}

/// Which Customize fields were set: what a change to several Paths gives each of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Fields {
    pattern: bool,
    width: bool,
    color: bool,
}

/// The preset the gallery rings and whether it shows the pencil (docs/design/presets.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Look {
    /// The preset every shown style came from; `None` when they came from different ones, or
    /// from none.
    ringed: Option<&'static str>,
    /// Some shown style differs from the ringed preset.
    modified: bool,
    /// The shown styles came from different presets.
    mixed: bool,
    /// The shown styles have different Patterns, so none is shown chosen and a click on any
    /// sets it on all.
    mixed_pattern: bool,
}

impl Look {
    /// The look of `styles`: one style, or each selected Path's.
    pub(super) fn of(styles: &[PathStyle]) -> Self {
        let Some((first, rest)) = styles.split_first() else {
            return Look::default();
        };
        let ringed = source(first).filter(|&name| rest.iter().all(|s| source(s) == Some(name)));
        let modified = ringed.is_some_and(|name| {
            PathStyle::picked(name)
                .is_some_and(|preset| !styles.iter().all(|s| preset.same_look(s)))
        });
        let mixed = rest.iter().any(|s| source(s) != source(first));
        let mixed_pattern = rest.iter().any(|s| s.pattern != first.pattern);
        Look {
            ringed,
            modified,
            mixed,
            mixed_pattern,
        }
    }
}

/// The preset `style` came from: the one it looks like, else the one last picked for it.
fn source(style: &PathStyle) -> Option<&'static str> {
    style.preset_name().or_else(|| {
        let last = style.preset.as_deref()?;
        PathStyle::presets()
            .into_iter()
            .map(|(name, _)| name)
            .find(|&name| name == last)
    })
}

/// `member` with the `fields` set taken from `after`: a change of one field made to several
/// Paths keeps each one's other fields and its preset.
fn carry(fields: Fields, after: &PathStyle, member: &PathStyle) -> PathStyle {
    let mut out = member.clone();
    if fields.pattern {
        out.pattern = after.pattern;
    }
    if fields.width {
        out.width = after.width;
    }
    if fields.color {
        out.color = after.color;
    }
    out
}

/// One `SetPathStyle` per distinct style in `styles`, giving it to every Path that gets it.
fn set_path_styles(styles: Vec<(Id, PathStyle)>) -> Vec<Command> {
    let mut groups: Vec<(PathStyle, Vec<Id>)> = Vec::new();
    for (id, style) in styles {
        match groups.iter_mut().find(|(s, _)| *s == style) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((style, vec![id])),
        }
    }
    groups
        .into_iter()
        .map(|(style, ids)| Command::SetPathStyle { ids, style })
        .collect()
}

/// Where the Customize Style row's open state is kept for the session.
pub(super) fn path_customize() -> egui::Id {
    egui::Id::unique("path customize style")
}

impl PropertiesPanel {
    /// The selected Paths (`members`, never empty): the header with the lock, the Style
    /// sections, then the Closed switch. Each change is one Undo step and changes every one.
    pub(super) fn path_properties(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        members: &[Member],
    ) {
        if members.is_empty() {
            return;
        }
        let ids: Vec<Id> = members.iter().map(|m| m.id).collect();
        let (title, noun) = match members {
            [single] => (node_name(editor.map(), single.id), "Path"),
            _ => (format!("{} Paths", members.len()), "Paths"),
        };
        self.object_header(ui, editor, &ids, &title, noun, |_| {});
        ui.add_space(theme::SPACING[2]);
        self.path_sections(ui, editor, members);
    }

    /// The Style sections and the Closed switch for the selected Paths (`members`), without
    /// the header: what the Path tool shows under its modes (#1205).
    pub(super) fn path_sections(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        members: &[Member],
    ) {
        let Some(first) = members.first() else {
            return;
        };
        let styles: Vec<PathStyle> = members.iter().map(|m| m.path.style.clone()).collect();
        let mut next = first.path.style.clone();
        let out = path_style_sections(ui, &mut next, Look::of(&styles));
        let changed: Vec<(Id, PathStyle)> = members
            .iter()
            .map(|m| {
                let style = if out.whole {
                    next.clone()
                } else {
                    carry(out.fields, &next, &m.path.style)
                };
                (m.id, style)
            })
            .zip(&styles)
            .filter(|((_, style), old)| style != *old)
            .map(|(change, _)| change)
            .collect();
        let mut edit = out.edit;
        // A click on the value every Path already has changes nothing and makes no Undo step.
        edit.changed &= !changed.is_empty();
        self.live.apply_all(editor, edit, "Change Path Style", || {
            set_path_styles(changed)
        });

        content_rule(ui);
        self.closed_switch(ui, editor, members);
    }

    /// The Closed switch: on while every selected Path is closed. A click closes them all, or
    /// opens them all when they all are, as one Undo step. A Path with fewer than three points
    /// can't be closed and stays open.
    fn closed_switch(&mut self, ui: &mut egui::Ui, editor: &mut Editor, members: &[Member]) {
        let closed = members.iter().all(|m| m.path.closed);
        let target = !closed;
        let commands: Vec<Command> = members
            .iter()
            .filter(|m| m.path.closed != target)
            .filter_map(|m| {
                let path = m.path.clone().with_closed(target);
                path.problem().is_none().then(|| Command::SetPath {
                    id: m.id,
                    path: Box::new(path),
                })
            })
            .collect();
        let clicked = ui
            .add_enabled_ui(!commands.is_empty(), |ui| {
                prop_widgets::switch_row(ui, CLOSED, closed)
            })
            .inner;
        if !clicked {
            return;
        }
        let label = match (target, members.len()) {
            (true, 1) => "Close Path",
            (true, _) => "Close Paths",
            (false, 1) => "Open Path",
            (false, _) => "Open Paths",
        };
        self.live
            .apply_all(editor, Edit::instant(), label, || commands);
    }
}

/// The Style heading, the gallery and Customize Style, editing `style`; `look` says which
/// preset is ringed and whether it shows the pencil.
pub(super) fn path_style_sections(
    ui: &mut egui::Ui,
    style: &mut PathStyle,
    look: Look,
) -> PathStyleEdit {
    let mut out = PathStyleEdit::default();
    prop_widgets::plain_section(ui, "Style", |ui| {
        if look.mixed {
            let palette = theme::palette(ui.ctx());
            ui.label(
                egui::RichText::new("Mixed presets")
                    .size(theme::CAPTION)
                    .color(palette.gold_text),
            );
        }
        ui.add_space(theme::SPACING[2]);
        out = style_gallery(ui, style, look);
    });
    out
}

/// The preset thumbnails, then Customize Style with Pattern, Width and Color
/// (docs/design/presets.md). The ringed thumbnail opens or closes Customize; another picks its
/// preset; the reset puts the ringed preset back.
fn style_gallery(ui: &mut egui::Ui, style: &mut PathStyle, look: Look) -> PathStyleEdit {
    let customize = path_customize();
    let presets = PathStyle::presets();
    let gap = theme::SPACING[1];
    let count = presets.len() as f32;
    let width = ((ui.available_width() - (count - 1.0) * gap) / count).max(24.0);
    let [w, h] = THUMBNAIL_BOX;
    let size = egui::vec2(width, width * (h / w) as f32);
    let mut picked = None;
    thumbnail_grid(ui, |ui| {
        for (name, preset) in &presets {
            let on = look.ringed == Some(*name);
            let clicked =
                thumbnail_button_with(ui, name, size, on, on && look.modified, |ui, rect| {
                    paint_thumbnail(ui, rect, preset);
                });
            if !clicked {
                continue;
            }
            if on {
                prop_widgets::toggle_disclosure(ui, customize);
            } else {
                picked = Some(*name);
            }
        }
    });
    let row = prop_widgets::customize_row(ui, customize, "Style", look.modified);
    let mut edit = Edit::default();
    let mut fields = Fields::default();
    if row.open {
        (edit, fields) = style_fields(ui, style, look.mixed_pattern);
    }
    let reset = row.reset.then_some(look.ringed).flatten();
    if let Some(preset) = picked.or(reset).and_then(PathStyle::picked) {
        *style = preset;
        return PathStyleEdit {
            edit: Edit::instant(),
            whole: true,
            fields: Fields::default(),
        };
    }
    PathStyleEdit {
        edit,
        whole: false,
        fields,
    }
}

/// Pattern, Width and Color, and which of them were set. With `mixed_pattern` no Pattern is
/// shown chosen, so a click on any sets it on every Path.
fn style_fields(ui: &mut egui::Ui, style: &mut PathStyle, mixed_pattern: bool) -> (Edit, Fields) {
    let mut edit = Edit::default();
    let mut fields = Fields::default();
    let mut chosen = PATTERNS
        .iter()
        .position(|&(pattern, _)| pattern == style.pattern && !mixed_pattern)
        .unwrap_or(usize::MAX);
    let names = PATTERNS.map(|(_, name)| name);
    prop_widgets::field_row(ui, "Pattern", Provenance::Plain, |ui| {
        if prop_widgets::segmented(ui, &names, &mut chosen)
            && let Some(&(pattern, _)) = PATTERNS.get(chosen)
        {
            style.pattern = pattern;
            fields.pattern = true;
            edit = Edit::instant();
        }
    });
    let default_width = style
        .preset
        .as_deref()
        .and_then(PathStyle::picked)
        .unwrap_or_default()
        .width;
    let width = prop_widgets::slider(
        ui,
        &mut style.width,
        &ScrubSpec::new("Width")
            .range(MIN_PATH_WIDTH, MAX_PATH_WIDTH)
            .slider_max(20.0)
            .step(0.25)
            .decimals(2)
            .unit("u")
            .default_value(default_width),
    );
    fields.width = width.changed;
    edit = merge_edits(edit, width);
    let color = color_row(ui, "Color", &mut style.color);
    fields.color = color.changed;
    (merge_edits(edit, color), fields)
}

/// A rule across the content width, 8 pt above and below, that sets the Closed switch apart
/// from the Style sections.
fn content_rule(ui: &mut egui::Ui) {
    let palette = theme::palette(ui.ctx());
    ui.add_space(theme::SPACING[2]);
    let x = ui.available_rect_before_wrap().x_range();
    ui.painter().hline(
        x,
        ui.cursor().top(),
        egui::Stroke::new(1.0, palette.border_subtle),
    );
    ui.add_space(theme::SPACING[2]);
}

/// A small parchment card with a wavy sample line drawn in `style`: its pattern, width and
/// color, each stroke of a Double line laid along the line's dashes or dots.
fn paint_thumbnail(ui: &egui::Ui, rect: egui::Rect, style: &PathStyle) {
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_FIELD, to_egui(THUMBNAIL_PAPER));
    let path = Path::new(THUMBNAIL_LINE.map(PathPoint::new).to_vec()).with_style(style.clone());
    let line = path.line();
    let k = rect.width() / THUMBNAIL_BOX[0] as f32;
    let at = |[x, y]: Point| egui::pos2(rect.left() + x as f32 * k, rect.top() + y as f32 * k);
    let color = to_egui(style.color);
    let dotted = style.pattern == PathPattern::Dotted;
    for stroke in style.strokes() {
        let width = stroke.width as f32 * k;
        for [start, end] in style.spans(path.length()) {
            let piece = offset(&cut(&line, start, end), stroke.offset);
            if dotted {
                let middle = cut(&line, (start + end) / 2.0, (start + end) / 2.0);
                if let Some(&point) = middle.first() {
                    painter.circle_filled(at(point), width / 2.0, color);
                }
            } else {
                let points = piece.into_iter().map(at).collect();
                painter.add(egui::Shape::line(points, egui::Stroke::new(width, color)));
            }
        }
    }
}

/// The part of `line` from `start` to `end`, distances along it.
fn cut(line: &[Point], start: f64, end: f64) -> Vec<Point> {
    let mut out = Vec::new();
    let mut walked = 0.0;
    for pair in line.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let next = walked + length;
        if next >= start && walked <= end && length > 0.0 {
            let along = |d: f64| {
                let t = ((d - walked) / length).clamp(0.0, 1.0);
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            };
            if out.is_empty() {
                out.push(along(start));
            }
            out.push(along(end.min(next)));
        }
        walked = next;
    }
    out
}

/// `line` moved `by` to its right, each point along the direction of its neighbors.
fn offset(line: &[Point], by: f64) -> Vec<Point> {
    if by == 0.0 {
        return line.to_vec();
    }
    (0..line.len())
        .map(|i| {
            let a = line[i.saturating_sub(1)];
            let b = line[(i + 1).min(line.len() - 1)];
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let length = dx.hypot(dy);
            if length == 0.0 {
                return line[i];
            }
            // The right of the direction of travel, with y pointing down.
            [line[i][0] - dy / length * by, line[i][1] + dx / length * by]
        })
        .collect()
}

fn to_egui(color: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(name: &str) -> PathStyle {
        PathStyle::picked(name).expect("a Path preset")
    }

    #[test]
    fn one_preset_style_is_ringed_without_the_pencil() {
        assert_eq!(
            Look::of(&[picked("Road")]),
            Look {
                ringed: Some("Road"),
                ..Look::default()
            }
        );
    }

    #[test]
    fn a_changed_preset_stays_ringed_with_the_pencil() {
        let style = PathStyle {
            width: 9.0,
            ..picked("Border")
        };
        assert_eq!(
            Look::of(&[style, picked("Border")]),
            Look {
                ringed: Some("Border"),
                modified: true,
                ..Look::default()
            }
        );
    }

    #[test]
    fn styles_from_different_presets_ring_none() {
        assert_eq!(
            Look::of(&[picked("Road"), picked("Trail")]),
            Look {
                mixed: true,
                mixed_pattern: true,
                ..Look::default()
            }
        );
    }

    #[test]
    fn carry_takes_only_the_fields_set() {
        let after = PathStyle {
            pattern: PathPattern::Double,
            ..picked("Trail")
        };
        let road = picked("Road");
        let fields = Fields {
            pattern: true,
            ..Fields::default()
        };
        assert_eq!(
            carry(fields, &after, &road),
            PathStyle {
                pattern: PathPattern::Double,
                ..road
            }
        );
    }

    #[test]
    fn cut_takes_the_part_between_two_distances() {
        let line = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(
            cut(&line, 5.0, 15.0),
            vec![[5.0, 0.0], [10.0, 0.0], [10.0, 5.0]]
        );
    }

    #[test]
    fn offset_moves_a_line_to_its_right() {
        assert_eq!(
            offset(&[[0.0, 0.0], [10.0, 0.0]], 2.0),
            vec![[0.0, 2.0], [10.0, 2.0]]
        );
    }
}
