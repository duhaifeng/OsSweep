use crate::glyph::{self, Glyph};
use egui::epaint::{Mesh, Shadow};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, vec2,
};
use std::f32::consts::{FRAC_PI_2, TAU};

pub const TEXT: Color32 = Color32::from_rgb(245, 242, 255);
pub const TEXT_DIM: Color32 = Color32::from_rgb(184, 176, 212);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(130, 123, 162);

pub const BG_TOP: Color32 = Color32::from_rgb(48, 27, 86);
pub const BG_MID: Color32 = Color32::from_rgb(28, 22, 64);
pub const BG_BOTTOM: Color32 = Color32::from_rgb(12, 20, 46);

pub const ACCENT_A: Color32 = Color32::from_rgb(244, 84, 160);
pub const ACCENT_B: Color32 = Color32::from_rgb(120, 96, 255);
pub const WARNING: Color32 = Color32::from_rgb(251, 191, 36);
pub const DIALOG: Color32 = Color32::from_rgb(34, 27, 66);

pub fn glass(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

pub fn border() -> Stroke {
    Stroke::new(1.0, glass(22))
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = DIALOG;
    visuals.window_stroke = border();
    visuals.window_corner_radius = CornerRadius::same(18);
    visuals.window_shadow = Shadow {
        offset: [0, 16],
        blur: 48,
        spread: 0,
        color: Color32::from_black_alpha(150),
    };
    visuals.extreme_bg_color = Color32::from_black_alpha(60);
    visuals.selection.bg_fill = ACCENT_B;
    visuals.widgets.noninteractive.bg_stroke = border();
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.corner_radius = CornerRadius::same(10);
        widget.fg_stroke = Stroke::new(1.0, TEXT);
    }
    visuals.widgets.inactive.weak_bg_fill = glass(14);
    visuals.widgets.inactive.bg_fill = glass(14);
    visuals.widgets.hovered.weak_bg_fill = glass(26);
    visuals.widgets.hovered.bg_fill = glass(26);
    visuals.widgets.active.weak_bg_fill = glass(36);
    visuals.widgets.active.bg_fill = glass(36);

    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 7.0);
    });
}

pub fn paint_background(painter: &Painter, rect: Rect) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), BG_TOP);
    mesh.colored_vertex(rect.right_top(), BG_MID);
    mesh.colored_vertex(rect.right_bottom(), BG_BOTTOM);
    mesh.colored_vertex(rect.left_bottom(), BG_MID);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));

    let glow = Pos2::new(rect.right() - 160.0, rect.top() + 120.0);
    for step in 0..10 {
        painter.circle_filled(
            glow,
            60.0 + step as f32 * 28.0,
            ACCENT_A.gamma_multiply(0.012),
        );
    }
}

pub fn rounded_gradient(painter: &Painter, rect: Rect, radius: f32, left: Color32, right: Color32) {
    let points = rounded_rect_points(rect, radius);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), left.lerp_to_gamma(right, 0.5));
    for point in &points {
        let t = ((point.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        mesh.colored_vertex(*point, left.lerp_to_gamma(right, t));
    }
    let count = points.len() as u32;
    for index in 0..count {
        mesh.add_triangle(0, 1 + index, 1 + (index + 1) % count);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn gradient_circle(painter: &Painter, center: Pos2, radius: f32, from: Color32, to: Color32) {
    const SEGMENTS: u32 = 96;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, from.lerp_to_gamma(to, 0.5));
    for index in 0..SEGMENTS {
        let angle = index as f32 / SEGMENTS as f32 * TAU;
        let offset = vec2(angle.cos(), angle.sin()) * radius;
        let t = ((offset.x + offset.y) / (2.0 * radius) + 0.5).clamp(0.0, 1.0);
        mesh.colored_vertex(center + offset, from.lerp_to_gamma(to, t));
    }
    for index in 0..SEGMENTS {
        mesh.add_triangle(0, 1 + index, 1 + (index + 1) % SEGMENTS);
    }
    painter.add(Shape::mesh(mesh));
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.0, from.lerp_to_gamma(to, 0.5)),
    );
}

pub fn arc(painter: &Painter, center: Pos2, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
    let segments = ((sweep.abs() / TAU) * 120.0).ceil().max(2.0) as usize;
    let points = (0..=segments)
        .map(|index| {
            let angle = start + sweep * index as f32 / segments as f32;
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(points, stroke));
}

pub fn sparkle(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let inner = radius * 0.28;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for step in 0..8 {
        let angle = step as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_2;
        let r = if step % 2 == 0 { radius } else { inner };
        mesh.colored_vertex(center + r * egui::vec2(angle.cos(), angle.sin()), color);
    }
    for step in 0..8 {
        mesh.add_triangle(0, 1 + step, 1 + (step + 1) % 8);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn icon_badge(painter: &Painter, center: Pos2, radius: f32, color: Color32, icon: &str) {
    painter.circle_filled(center, radius, color.gamma_multiply(0.22));
    painter.text(
        center,
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(radius * 1.05),
        color,
    );
}

pub fn glyph_badge(painter: &Painter, center: Pos2, radius: f32, color: Color32, glyph: Glyph) {
    painter.circle_filled(center, radius, color.gamma_multiply(0.22));
    glyph::draw(painter, center, radius * 0.6, color, glyph);
}

pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let font = FontId::proportional(15.0);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), TEXT)
        .size()
        .x;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width + 48.0, 44.0), sense);
    let hover = ui
        .ctx()
        .animate_bool(response.id, enabled && response.hovered());
    let painter = ui.painter();

    if enabled {
        painter.rect_filled(
            rect.expand(3.0 + 3.0 * hover),
            CornerRadius::same(16),
            ACCENT_A.gamma_multiply(0.10 + 0.12 * hover),
        );
        rounded_gradient(
            painter,
            rect,
            13.0,
            ACCENT_A.lerp_to_gamma(Color32::WHITE, 0.12 * hover),
            ACCENT_B.lerp_to_gamma(Color32::WHITE, 0.12 * hover),
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            font,
            Color32::WHITE,
        );
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        painter.rect_filled(rect, CornerRadius::same(13), glass(14));
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, TEXT_FAINT);
        response
    }
}

pub fn ghost_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let font = FontId::proportional(14.0);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), TEXT)
        .size()
        .x;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width + 36.0, 44.0), sense);
    let hover = ui
        .ctx()
        .animate_bool(response.id, enabled && response.hovered());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(13),
        glass(14 + (16.0 * hover) as u8),
    );
    painter.rect_stroke(rect, CornerRadius::same(13), border(), StrokeKind::Inside);
    let color = if enabled { TEXT } else { TEXT_FAINT };
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// 确认弹窗底部的取消 / 确认按钮行。
pub fn dialog_action_row(
    ui: &mut Ui,
    cancel: &str,
    confirm: &str,
) -> (egui::Response, egui::Response) {
    let mut cancel_response = None;
    let mut confirm_response = None;
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let col = ((ui.available_width() - spacing) / 2.0).max(0.0);
        ui.allocate_ui_with_layout(
            egui::vec2(col, 44.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                cancel_response = Some(ghost_button(ui, cancel, true));
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(col, 44.0),
            egui::Layout::top_down_justified(egui::Align::LEFT),
            |ui| {
                confirm_response = Some(primary_button(ui, confirm, true));
            },
        );
    });
    (
        cancel_response.expect("cancel button"),
        confirm_response.expect("confirm button"),
    )
}

pub fn check_box(painter: &Painter, rect: Rect, checked: bool) {
    if checked {
        rounded_gradient(painter, rect, 6.0, ACCENT_A, ACCENT_B);
        glyph::draw(painter, rect.center(), 5.0, Color32::WHITE, Glyph::Check);
    } else {
        painter.rect_filled(rect, CornerRadius::same(6), glass(8));
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.5, glass(70)),
            StrokeKind::Inside,
        );
    }
}

pub fn progress_bar(painter: &Painter, rect: Rect, fraction: f32) {
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, CornerRadius::from(radius), glass(20));
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let mut filled = rect;
        filled.set_width((rect.width() * fraction).max(rect.height()));
        rounded_gradient(painter, filled, radius, ACCENT_A, ACCENT_B);
    }
}

pub const ARC_TOP: f32 = -FRAC_PI_2;

fn rounded_rect_points(rect: Rect, radius: f32) -> Vec<Pos2> {
    const STEPS: usize = 8;
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (
            Pos2::new(rect.right() - radius, rect.top() + radius),
            -FRAC_PI_2,
        ),
        (
            Pos2::new(rect.right() - radius, rect.bottom() - radius),
            0.0,
        ),
        (
            Pos2::new(rect.left() + radius, rect.bottom() - radius),
            FRAC_PI_2,
        ),
        (
            Pos2::new(rect.left() + radius, rect.top() + radius),
            FRAC_PI_2 * 2.0,
        ),
    ];
    let mut points = Vec::with_capacity(corners.len() * (STEPS + 1));
    for (center, start) in corners {
        for step in 0..=STEPS {
            let angle = start + FRAC_PI_2 * step as f32 / STEPS as f32;
            points.push(center + Vec2::new(angle.cos(), angle.sin()) * radius);
        }
    }
    points
}
