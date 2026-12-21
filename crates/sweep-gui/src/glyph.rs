//! 矢量图标：用线条直接画出来，不依赖系统 emoji 字体，所以在圆形底座里能精确居中。

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Scan,
    Uninstall,
    Cache,
    Log,
    Developer,
    Package,
    Disk,
    Search,
    Shield,
    Undo,
    Bolt,
    Check,
}

/// 在 `center` 处画一个图标，`half` 是图标外接方框的半边长。
pub fn draw(painter: &Painter, center: Pos2, half: f32, color: Color32, glyph: Glyph) {
    let width = match glyph {
        Glyph::Check => (half * 0.26).max(1.8),
        _ => (half * 0.16).max(1.3),
    };
    let pen = Pen {
        painter,
        center,
        half,
        color,
        width,
    };

    match glyph {
        Glyph::Scan => {
            pen.star(-0.12, 0.1, 0.95);
            pen.star(0.62, -0.62, 0.38);
        }
        Glyph::Uninstall => {
            pen.open(&[(-0.82, 0.05), (-0.82, 0.8), (0.82, 0.8), (0.82, 0.05)]);
            pen.open(&[(0.0, -0.85), (0.0, 0.4)]);
            pen.open(&[(-0.42, 0.0), (0.0, 0.42), (0.42, 0.0)]);
        }
        Glyph::Cache => {
            let (rx, ry) = (0.82, 0.3);
            pen.open(&pen_ellipse(0.0, -0.62, rx, ry, 0.0, TAU));
            pen.open(&pen_ellipse(0.0, 0.0, rx, ry, 0.0, PI));
            pen.open(&pen_ellipse(0.0, 0.62, rx, ry, 0.0, PI));
            pen.open(&[(-rx, -0.62), (-rx, 0.62)]);
            pen.open(&[(rx, -0.62), (rx, 0.62)]);
        }
        Glyph::Log => {
            let rect = Rect::from_center_size(center, vec2(half * 1.4, half * 1.8));
            painter.rect_stroke(
                rect,
                CornerRadius::same((half * 0.22) as u8),
                Stroke::new(width, color),
                StrokeKind::Middle,
            );
            pen.open(&[(-0.3, -0.38), (0.3, -0.38)]);
            pen.open(&[(-0.3, 0.02), (0.3, 0.02)]);
            pen.open(&[(-0.3, 0.42), (0.1, 0.42)]);
        }
        Glyph::Developer => {
            pen.open(&[(-0.4, -0.55), (-0.92, 0.0), (-0.4, 0.55)]);
            pen.open(&[(0.4, -0.55), (0.92, 0.0), (0.4, 0.55)]);
            pen.open(&[(0.17, -0.7), (-0.17, 0.7)]);
        }
        Glyph::Package => {
            let k = 0.95;
            let hex = [
                (0.0, -k),
                (0.866 * k, -0.5 * k),
                (0.866 * k, 0.5 * k),
                (0.0, k),
                (-0.866 * k, 0.5 * k),
                (-0.866 * k, -0.5 * k),
            ];
            pen.closed(&hex);
            pen.open(&[hex[5], (0.0, 0.0), hex[1]]);
            pen.open(&[(0.0, 0.0), hex[3]]);
        }
        Glyph::Disk => {
            let rect = Rect::from_center_size(
                center + vec2(0.0, half * 0.1),
                vec2(half * 1.9, half * 1.2),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same((half * 0.3) as u8),
                Stroke::new(width, color),
                StrokeKind::Middle,
            );
            pen.open(&[(-0.5, 0.1), (0.1, 0.1)]);
            painter.circle_filled(pen.at(0.58, 0.1), width * 0.9, color);
        }
        Glyph::Search => {
            painter.circle_stroke(pen.at(-0.14, -0.14), half * 0.62, Stroke::new(width, color));
            pen.open(&[(0.32, 0.32), (0.88, 0.88)]);
        }
        Glyph::Shield => {
            pen.closed(&[
                (0.0, -0.95),
                (0.8, -0.62),
                (0.8, 0.08),
                (0.0, 0.95),
                (-0.8, 0.08),
                (-0.8, -0.62),
            ]);
            pen.open(&[(-0.3, 0.0), (-0.06, 0.28), (0.34, -0.22)]);
        }
        Glyph::Undo => {
            let points: Vec<(f32, f32)> = pen_ellipse(
                0.0,
                0.1,
                0.65,
                0.65,
                -185f32.to_radians(),
                30f32.to_radians(),
            );
            pen.open(&points);
            pen.open(&[(-0.98, 0.15), (-0.65, 0.5), (-0.32, 0.15)]);
        }
        Glyph::Bolt => {
            pen.closed(&[
                (0.15, -0.95),
                (-0.62, 0.12),
                (-0.05, 0.12),
                (-0.2, 0.95),
                (0.62, -0.22),
                (0.05, -0.22),
            ]);
        }
        Glyph::Check => {
            pen.open(&[(-0.62, 0.02), (-0.18, 0.48), (0.66, -0.46)]);
        }
    }
}

struct Pen<'a> {
    painter: &'a Painter,
    center: Pos2,
    half: f32,
    color: Color32,
    width: f32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.center + vec2(x, y) * self.half
    }

    fn points(&self, points: &[(f32, f32)]) -> Vec<Pos2> {
        points.iter().map(|&(x, y)| self.at(x, y)).collect()
    }

    /// 开放折线，两端补圆点，得到圆头线帽。
    fn open(&self, points: &[(f32, f32)]) {
        let points = self.points(points);
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            self.painter
                .circle_filled(*first, self.width / 2.0, self.color);
            self.painter
                .circle_filled(*last, self.width / 2.0, self.color);
        }
        self.painter
            .add(Shape::line(points, Stroke::new(self.width, self.color)));
    }

    fn closed(&self, points: &[(f32, f32)]) {
        let points = self.points(points);
        for point in &points {
            self.painter
                .circle_filled(*point, self.width / 2.0, self.color);
        }
        self.painter.add(Shape::closed_line(
            points,
            Stroke::new(self.width, self.color),
        ));
    }

    /// 实心四角星。
    fn star(&self, x: f32, y: f32, radius: f32) {
        let center = self.at(x, y);
        let outer = radius * self.half;
        crate::theme::sparkle(self.painter, center, outer, self.color);
    }
}

fn pen_ellipse(cx: f32, cy: f32, rx: f32, ry: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 28;
    (0..=STEPS)
        .map(|step| {
            let angle = from + (to - from) * step as f32 / STEPS as f32;
            (cx + rx * angle.cos(), cy + ry * angle.sin())
        })
        .collect()
}
