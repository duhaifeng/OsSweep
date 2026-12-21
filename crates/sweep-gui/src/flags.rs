//! 语言切换用的国旗，直接绘制，不依赖 emoji 字体。

use crate::i18n::Locale;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2};

const CN_RED: Color32 = Color32::from_rgb(222, 41, 16);
const CN_YELLOW: Color32 = Color32::from_rgb(255, 222, 0);
const US_RED: Color32 = Color32::from_rgb(179, 25, 66);
const US_BLUE: Color32 = Color32::from_rgb(10, 49, 97);

pub fn draw_locale(painter: &Painter, rect: Rect, locale: Locale) {
    let flag = fit_flag_rect(rect);
    match locale {
        Locale::ZhHans => draw_china(painter, flag),
        Locale::En => draw_united_states(painter, flag),
    }
}

fn fit_flag_rect(rect: Rect) -> Rect {
    const ASPECT: f32 = 3.0 / 2.0;
    let mut width = rect.width();
    let mut height = width / ASPECT;
    if height > rect.height() {
        height = rect.height();
        width = height * ASPECT;
    }
    Rect::from_center_size(rect.center(), Vec2::new(width, height))
}

fn draw_china(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(3), CN_RED);
    let star = |x: f32, y: f32, radius: f32, rotation: f32| {
        five_point_star(
            painter,
            pos2(
                rect.left() + rect.width() * x,
                rect.top() + rect.height() * y,
            ),
            rect.height() * radius,
            rotation,
            CN_YELLOW,
        );
    };
    star(0.17, 0.30, 0.22, 0.0);
    star(0.34, 0.14, 0.08, 0.4);
    star(0.42, 0.27, 0.08, 0.7);
    star(0.42, 0.44, 0.08, 1.0);
    star(0.34, 0.56, 0.08, 1.3);
}

fn draw_united_states(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(3), Color32::WHITE);
    let stripe = rect.height() / 13.0;
    for index in (0..13).step_by(2) {
        let top = rect.top() + stripe * index as f32;
        painter.rect_filled(
            Rect::from_min_max(
                pos2(rect.left(), top),
                pos2(rect.right(), (top + stripe).min(rect.bottom())),
            ),
            CornerRadius::ZERO,
            US_RED,
        );
    }
    let canton = Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.40, stripe * 7.0));
    painter.rect_filled(canton, CornerRadius::ZERO, US_BLUE);
    for row in 0..5 {
        for col in 0..6 {
            let x = canton.left() + canton.width() * (col as f32 + 0.5) / 6.0;
            let y = canton.top() + canton.height() * (row as f32 + 0.5) / 5.0;
            painter.circle_filled(pos2(x, y), (rect.height() * 0.035).max(0.6), Color32::WHITE);
        }
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, Color32::from_black_alpha(40)),
        egui::StrokeKind::Inside,
    );
}

fn five_point_star(painter: &Painter, center: Pos2, radius: f32, rotation: f32, color: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, color);
    for step in 0..10 {
        let angle =
            rotation - std::f32::consts::FRAC_PI_2 + step as f32 * std::f32::consts::PI / 5.0;
        let r = if step % 2 == 0 { radius } else { radius * 0.38 };
        mesh.colored_vertex(center + Vec2::angled(angle) * r, color);
    }
    for step in 0..10 {
        mesh.add_triangle(0, 1 + step, 1 + (step + 1) % 10);
    }
    painter.add(Shape::mesh(mesh));
}
