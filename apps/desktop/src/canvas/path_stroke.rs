//! A Path's line drawn in its style with egui shapes: its pattern, width and color, each stroke
//! of a Double line laid along the line's dashes or dots. The Path style thumbnails (#1206) and
//! the Path tool's preview while drawing (#1208) both draw with it; the Map's own Paths are drawn
//! by `starscript-render`.

use eframe::egui;
use starscript_core::{Path, PathPattern, Point};

/// The shapes that draw `path`'s line in its style. `at` places a Canvas point on screen,
/// `scale` turns a Canvas-unit width into points, and no stroke is drawn thinner than
/// `min_width` points.
pub(crate) fn styled_line(
    path: &Path,
    at: impl Fn(Point) -> egui::Pos2,
    scale: f32,
    min_width: f32,
    color: egui::Color32,
) -> Vec<egui::Shape> {
    let style = &path.style;
    let line = path.line();
    let dotted = style.pattern == PathPattern::Dotted;
    let mut shapes = Vec::new();
    for stroke in style.strokes() {
        let width = (stroke.width as f32 * scale).max(min_width);
        for [start, end] in style.spans(path.length()) {
            if dotted {
                let middle = cut(&line, (start + end) / 2.0, (start + end) / 2.0);
                if let Some(&point) = middle.first() {
                    shapes.push(egui::Shape::circle_filled(at(point), width / 2.0, color));
                }
            } else {
                let piece = offset(&cut(&line, start, end), stroke.offset);
                let points = piece.into_iter().map(&at).collect();
                shapes.push(egui::Shape::line(points, egui::Stroke::new(width, color)));
            }
        }
    }
    shapes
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

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{PathPoint, PathStyle};

    /// The shapes of a level line 200 units long in `pattern`, one Canvas unit to a point.
    fn shapes(pattern: PathPattern) -> Vec<egui::Shape> {
        let style = PathStyle {
            pattern,
            ..PathStyle::default()
        };
        let path = Path::new(vec![
            PathPoint::new([0.0, 0.0]),
            PathPoint::new([200.0, 0.0]),
        ])
        .with_style(style);
        let at = |[x, y]: Point| egui::pos2(x as f32, y as f32);
        styled_line(&path, at, 1.0, 0.0, egui::Color32::BLACK)
    }

    fn lines(shapes: &[egui::Shape]) -> usize {
        shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Path(_)))
            .count()
    }

    #[test]
    fn each_pattern_draws_its_own_shapes() {
        let solid = shapes(PathPattern::Solid);
        assert_eq!((solid.len(), lines(&solid)), (1, 1));
        let double = shapes(PathPattern::Double);
        assert_eq!((double.len(), lines(&double)), (2, 2));
        let dashed = shapes(PathPattern::Dashed);
        assert!(dashed.len() > 1 && lines(&dashed) == dashed.len());
        let dotted = shapes(PathPattern::Dotted);
        assert!(dotted.len() > 1);
        assert!(dotted.iter().all(|s| matches!(s, egui::Shape::Circle(_))));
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
