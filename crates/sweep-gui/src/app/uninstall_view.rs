//! 「应用卸载」页面：应用列表、残留分析、确认卸载。

use super::{Nav, OsSweepApp, ellipsize, empty_state, section_label, shorten_home};
use crate::glyph::Glyph;
use crate::i18n::Strings;
use crate::icons::IconCache;
use crate::theme::{
    self, ACCENT_A, ACCENT_B, TEXT, TEXT_DIM, TEXT_FAINT, WARNING, ghost_button, glass,
    primary_button,
};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use sweep_core::{
    AppAnalysis, AppFile, CleanReport, InstalledApp, analyze_app, format_bytes, is_app_running,
    list_installed_apps, uninstall_app,
};

const LIST_WIDTH: f32 = 300.0;
const BADGE_COLORS: [Color32; 6] = [
    Color32::from_rgb(96, 165, 250),
    Color32::from_rgb(52, 211, 153),
    Color32::from_rgb(251, 191, 36),
    Color32::from_rgb(244, 114, 182),
    Color32::from_rgb(167, 139, 250),
    Color32::from_rgb(45, 212, 191),
];

enum UninstallEvent {
    Apps(Vec<InstalledApp>),
    Analysis(Box<AppAnalysis>, bool),
    Done(String, CleanReport),
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SortKey {
    Name,
    #[default]
    Size,
}

#[derive(Default)]
pub struct UninstallState {
    apps: Option<Vec<InstalledApp>>,
    loading: bool,
    search: String,
    sort: SortKey,
    icons: IconCache,
    analysis: Option<AppAnalysis>,
    analyzing: Option<PathBuf>,
    running: bool,
    pub(super) confirm: bool,
    pub(super) busy: bool,
    rx: Option<Receiver<UninstallEvent>>,
}

impl UninstallState {
    pub(super) fn is_working(&self) -> bool {
        self.loading || self.analyzing.is_some() || self.busy
    }

    pub(super) fn ensure_loaded(&mut self, ctx: &egui::Context) {
        if self.apps.is_none() && !self.loading {
            self.load_apps(ctx);
        }
    }

    fn channel(&mut self) -> mpsc::Sender<UninstallEvent> {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        tx
    }

    fn load_apps(&mut self, ctx: &egui::Context) {
        self.loading = true;
        let tx = self.channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(UninstallEvent::Apps(list_installed_apps()));
            ctx.request_repaint();
        });
    }

    fn analyze(&mut self, app: InstalledApp, ctx: &egui::Context) {
        let Some(installed) = self.apps.clone() else {
            return;
        };
        self.analyzing = Some(app.path.clone());
        self.analysis = None;
        let tx = self.channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let analysis = analyze_app(&app, &installed);
            let running = is_app_running(&app);
            let _ = tx.send(UninstallEvent::Analysis(Box::new(analysis), running));
            ctx.request_repaint();
        });
    }

    fn start_uninstall(&mut self, ctx: &egui::Context) {
        self.confirm = false;
        let Some(analysis) = &self.analysis else {
            return;
        };
        let files: Vec<AppFile> = analysis.files.clone();
        let app = analysis.app.clone();
        let name = app.name.clone();
        self.busy = true;
        let tx = self.channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let report = uninstall_app(&app, &files);
            let _ = tx.send(UninstallEvent::Done(name, report));
            ctx.request_repaint();
        });
    }

    /// 处理后台事件；有需要提示用户的结果时返回提示文案。
    pub(super) fn poll(&mut self, ctx: &egui::Context, strings: &Strings) -> Option<String> {
        let mut message = None;
        let mut reload = false;
        while let Some(event) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            match event {
                UninstallEvent::Apps(apps) => {
                    self.loading = false;
                    self.apps = Some(apps);
                }
                UninstallEvent::Analysis(analysis, running) => {
                    self.analyzing = None;
                    self.running = running;
                    self.analysis = Some(*analysis);
                }
                UninstallEvent::Done(name, report) => {
                    self.busy = false;
                    self.analysis = None;
                    reload = true;
                    message = Some(if report.failed == 0 {
                        Strings::fill(strings.uninstalled, &[&name, &format_bytes(report.bytes)])
                    } else {
                        Strings::fill(
                            strings.uninstalled_partial,
                            &[&name, &report.failed.to_string()],
                        )
                    });
                }
            }
        }
        if reload {
            self.load_apps(ctx);
        }
        message
    }

    fn selected_bytes(&self) -> u64 {
        self.analysis
            .as_ref()
            .map_or(0, AppAnalysis::selected_bytes)
    }

    fn can_uninstall(&self) -> bool {
        let Some(analysis) = &self.analysis else {
            return false;
        };
        !self.running
            && !self.busy
            && (analysis.app.package.is_some() || analysis.selected_bytes() > 0)
    }
}

impl OsSweepApp {
    pub(super) fn draw_uninstall(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let full = ui.available_rect_before_wrap();
        let gap = 24.0;
        let list_rect =
            Rect::from_min_max(full.min, Pos2::new(full.left() + LIST_WIDTH, full.bottom()));
        let detail_rect =
            Rect::from_min_max(Pos2::new(list_rect.right() + gap, full.top()), full.max);

        ui.scope_builder(UiBuilder::new().max_rect(list_rect), |ui| {
            self.draw_app_list(ui, ctx);
        });
        ui.scope_builder(UiBuilder::new().max_rect(detail_rect), |ui| {
            self.draw_app_detail(ui);
        });
    }

    fn draw_app_list(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let strings = self.t();
        let state = &mut self.uninstall;
        ui.label(
            RichText::new(strings.uninstall)
                .size(24.0)
                .strong()
                .color(TEXT),
        );
        ui.add_space(2.0);
        let count = state.apps.as_ref().map_or(0, Vec::len);
        ui.label(
            RichText::new(if state.loading && count == 0 {
                strings.loading_apps.to_owned()
            } else {
                Strings::fill(strings.installed_apps, &[&count.to_string()])
            })
            .size(13.0)
            .color(TEXT_DIM),
        );
        ui.add_space(14.0);

        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .hint_text(strings.search_apps)
                .margin(Margin::symmetric(14, 10))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        sort_switch(ui, &mut state.sort, strings);
        ui.add_space(8.0);

        let needle = state.search.trim().to_lowercase();
        let selected_path = state.analysis.as_ref().map(|a| a.app.path.clone());
        let analyzing = state.analyzing.clone();
        let mut clicked: Option<InstalledApp> = None;

        let mut visible: Vec<InstalledApp> = state
            .apps
            .iter()
            .flatten()
            .filter(|app| {
                needle.is_empty()
                    || app.name.to_lowercase().contains(&needle)
                    || app
                        .id
                        .as_deref()
                        .is_some_and(|id| id.to_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        match state.sort {
            SortKey::Name => visible.sort_by_key(|app| app.name.to_lowercase()),
            SortKey::Size => visible.sort_by(|a, b| {
                b.total_bytes
                    .cmp(&a.total_bytes)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
        }

        egui::ScrollArea::vertical()
            .id_salt("app_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if state.loading && state.apps.is_none() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(28.0)));
                }
                for app in &visible {
                    let active = selected_path.as_ref() == Some(&app.path)
                        || analyzing.as_ref() == Some(&app.path);
                    let icon = state.icons.get(ctx, app);
                    if app_row(ui, app, active, icon.as_ref()).clicked() {
                        clicked = Some(app.clone());
                    }
                }
            });

        if let Some(app) = clicked {
            state.analyze(app, ctx);
        }
    }

    fn draw_app_detail(&mut self, ui: &mut Ui) {
        let strings = self.t();
        let state = &mut self.uninstall;

        if let Some(path) = &state.analyzing {
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() / 2.0 - 50.0);
                ui.add(egui::Spinner::new().size(32.0));
                ui.add_space(12.0);
                ui.label(
                    RichText::new(Strings::fill(strings.analyzing_app, &[&name]))
                        .size(14.0)
                        .color(TEXT_DIM),
                );
            });
            return;
        }

        let running = state.running;
        let header_icon = state
            .analysis
            .as_ref()
            .and_then(|analysis| state.icons.get(ui.ctx(), &analysis.app));
        let Some(analysis) = state.analysis.as_mut() else {
            empty_state(
                ui,
                Glyph::Uninstall,
                strings.pick_app_title,
                strings.pick_app_hint,
            );
            return;
        };

        let color = badge_color(&analysis.app.name);
        let initial = initial_of(&analysis.app.name);
        let total = analysis.total_bytes();
        let all_selected = analysis.files.iter().all(|file| file.selected);

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
            match &header_icon {
                Some(texture) => paint_icon(ui.painter(), rect.shrink(2.0), texture),
                None => theme::icon_badge(ui.painter(), rect.center(), 28.0, color, &initial),
            }
            ui.add_space(6.0);
            let right_width = 215.0;
            ui.vertical(|ui| {
                ui.set_max_width((ui.available_width() - right_width).max(120.0));
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&analysis.app.name)
                            .size(24.0)
                            .strong()
                            .color(TEXT),
                    )
                    .truncate(),
                );
                let mut sub = Vec::new();
                if let Some(version) = &analysis.app.version {
                    sub.push(format!("v{version}"));
                }
                if let Some(id) = &analysis.app.id {
                    sub.push(id.clone());
                }
                ui.add(
                    egui::Label::new(RichText::new(sub.join("  ·  ")).size(13.0).color(TEXT_DIM))
                        .truncate(),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !analysis.files.is_empty()
                    && ghost_button(
                        ui,
                        if all_selected {
                            strings.select_none
                        } else {
                            strings.select_all
                        },
                        true,
                    )
                    .clicked()
                {
                    for file in &mut analysis.files {
                        file.selected = !all_selected;
                    }
                }
                ui.add_space(8.0);
                let (rect, _) = ui.allocate_exact_size(vec2(130.0, 52.0), Sense::hover());
                let painter = ui.painter();
                painter.text(
                    Pos2::new(rect.right(), rect.top() + 18.0),
                    Align2::RIGHT_CENTER,
                    format_bytes(total),
                    FontId::proportional(22.0),
                    TEXT,
                );
                painter.text(
                    Pos2::new(rect.right(), rect.top() + 40.0),
                    Align2::RIGHT_CENTER,
                    strings.total_usage,
                    FontId::proportional(12.0),
                    TEXT_FAINT,
                );
            });
        });
        ui.add_space(16.0);

        if running {
            Frame::new()
                .fill(WARNING.gamma_multiply(0.14))
                .stroke(Stroke::new(1.0, WARNING.gamma_multiply(0.5)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("⚠ {}", strings.app_running))
                            .size(13.0)
                            .color(WARNING),
                    );
                });
            ui.add_space(12.0);
        }

        if let Some(package) = &analysis.app.package {
            ui.label(
                RichText::new(Strings::fill(
                    strings.package_remove_hint,
                    &[&package.command_label()],
                ))
                .size(12.5)
                .color(TEXT_FAINT),
            );
            ui.add_space(8.0);
        } else if !analysis.app.removable {
            ui.label(
                RichText::new(strings.system_package_hint)
                    .size(12.5)
                    .color(TEXT_FAINT),
            );
            ui.add_space(8.0);
        }

        if analysis.files.is_empty() {
            empty_state(
                ui,
                Glyph::Scan,
                strings.no_app_files_title,
                strings.no_app_files_hint,
            );
            return;
        }

        egui::ScrollArea::vertical()
            .id_salt("app_files")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let exact_count = analysis.files.iter().filter(|f| f.exact).count();
                if exact_count > 0 {
                    section_label(ui, strings.exact_matches);
                }
                for file in analysis.files.iter_mut().filter(|f| f.exact) {
                    file_row(ui, file, strings);
                }
                if exact_count < analysis.files.len() {
                    ui.add_space(14.0);
                    section_label(ui, strings.name_matches);
                }
                for file in analysis.files.iter_mut().filter(|f| !f.exact) {
                    file_row(ui, file, strings);
                }
                ui.add_space(12.0);
            });
    }

    pub(super) fn draw_uninstall_bar(&mut self, ui: &mut Ui) {
        let strings = self.t();
        let selected = self.uninstall.selected_bytes();
        let enabled = self.uninstall.can_uninstall();
        let busy = self.uninstall.busy;
        Frame::new()
            .fill(Color32::from_black_alpha(70))
            .stroke(theme::border())
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(18, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(strings.selected).size(12.0).color(TEXT_FAINT));
                        ui.label(
                            RichText::new(format_bytes(selected))
                                .size(18.0)
                                .strong()
                                .color(TEXT),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if busy {
                            strings.uninstalling
                        } else {
                            strings.uninstall_selected
                        };
                        if primary_button(ui, label, enabled).clicked() {
                            self.uninstall.confirm = true;
                        }
                    });
                });
            });
    }

    pub(super) fn has_uninstall_bar(&self) -> bool {
        self.nav == Nav::Uninstall && self.uninstall.analysis.is_some()
    }

    pub(super) fn draw_confirm_uninstall(&mut self, ctx: &egui::Context) {
        let strings = self.t();
        let Some(analysis) = &self.uninstall.analysis else {
            self.uninstall.confirm = false;
            return;
        };
        let name = analysis.app.name.clone();
        let selected = analysis.selected_bytes();
        let count = analysis.files.iter().filter(|f| f.selected).count();
        let has_system = analysis.files.iter().any(|f| f.selected && f.system_level);
        let package_label = analysis
            .app
            .package
            .as_ref()
            .map(|package| package.command_label());

        egui::Modal::new(egui::Id::unique("confirm_uninstall"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(
                Frame::new()
                    .fill(theme::DIALOG)
                    .stroke(theme::border())
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::same(28)),
            )
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                    theme::gradient_circle(ui.painter(), rect.center(), 30.0, ACCENT_A, ACCENT_B);
                    theme::sparkle(ui.painter(), rect.center(), 16.0, Color32::WHITE);
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(Strings::fill(strings.uninstall_named, &[&name]))
                            .size(20.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format_bytes(selected))
                            .size(34.0)
                            .strong()
                            .color(TEXT),
                    );
                    if count > 0 {
                        ui.label(
                            RichText::new(Strings::fill(
                                strings.uninstall_confirm_hint,
                                &[&count.to_string()],
                            ))
                            .size(13.0)
                            .color(TEXT_DIM),
                        );
                    }
                    if let Some(package_label) = &package_label {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(Strings::fill(
                                strings.package_remove_confirm,
                                &[package_label],
                            ))
                            .size(13.0)
                            .color(WARNING),
                        );
                    }
                    if has_system {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("⚠ {}", strings.uninstall_system_warning))
                                .size(13.0)
                                .color(WARNING),
                        );
                    }
                    ui.add_space(22.0);
                });
                let (cancel, confirm) =
                    theme::dialog_action_row(ui, strings.cancel, strings.confirm_uninstall);
                if cancel.clicked() {
                    self.uninstall.confirm = false;
                }
                if confirm.clicked() {
                    self.uninstall.start_uninstall(ctx);
                }
            });
    }
}

fn badge_color(name: &str) -> Color32 {
    let hash = name.bytes().fold(0_usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(b as usize)
    });
    BADGE_COLORS[hash % BADGE_COLORS.len()]
}

fn initial_of(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".to_owned())
}

/// 名称 / 大小 分段切换。
fn sort_switch(ui: &mut Ui, sort: &mut SortKey, strings: &Strings) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), glass(8));
    let half = rect.width() / 2.0;
    for (index, (key, label)) in [
        (SortKey::Name, strings.sort_by_name),
        (SortKey::Size, strings.sort_by_size),
    ]
    .into_iter()
    .enumerate()
    {
        let cell = Rect::from_min_size(
            Pos2::new(rect.left() + half * index as f32, rect.top()),
            vec2(half, rect.height()),
        )
        .shrink(3.0);
        let response = ui.interact(cell, ui.scope_id().with(("sort", index)), Sense::click());
        let active = *sort == key;
        if active {
            ui.painter()
                .rect_filled(cell, CornerRadius::same(7), glass(30));
        } else if response.hovered() {
            ui.painter()
                .rect_filled(cell, CornerRadius::same(7), glass(14));
        }
        ui.painter().text(
            cell.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.5),
            if active { TEXT } else { TEXT_DIM },
        );
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *sort = key;
        }
    }
}

fn paint_icon(painter: &egui::Painter, rect: Rect, texture: &egui::TextureHandle) {
    painter.image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn app_row(
    ui: &mut Ui,
    app: &InstalledApp,
    active: bool,
    icon: Option<&egui::TextureHandle>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let painter = ui.painter();

    if active {
        painter.rect_filled(rect, CornerRadius::same(14), glass(24));
        painter.rect_stroke(
            rect,
            CornerRadius::same(14),
            Stroke::new(1.0, ACCENT_A.gamma_multiply(0.7)),
            StrokeKind::Inside,
        );
    } else if hover > 0.0 {
        painter.rect_filled(rect, CornerRadius::same(14), glass((14.0 * hover) as u8));
    }

    let icon_center = Pos2::new(rect.left() + 28.0, rect.center().y);
    match icon {
        Some(texture) => paint_icon(
            painter,
            Rect::from_center_size(icon_center, vec2(36.0, 36.0)),
            texture,
        ),
        None => theme::icon_badge(
            painter,
            icon_center,
            18.0,
            badge_color(&app.name),
            &initial_of(&app.name),
        ),
    }
    let text_left = rect.left() + 58.0;
    let max_chars = ((rect.width() - 58.0 - 70.0) / 8.0) as usize;
    painter.text(
        Pos2::new(text_left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        ellipsize(&app.name, max_chars),
        FontId::proportional(14.0),
        TEXT,
    );
    painter.text(
        Pos2::new(text_left, rect.center().y + 11.0),
        Align2::LEFT_CENTER,
        app.version
            .as_deref()
            .map(|v| format!("v{v}"))
            .unwrap_or_default(),
        FontId::proportional(11.5),
        TEXT_FAINT,
    );
    if app.total_bytes > 0 {
        painter.text(
            Pos2::new(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format_bytes(app.total_bytes),
            FontId::proportional(12.5),
            TEXT_DIM,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn file_row(ui: &mut Ui, file: &mut AppFile, strings: &Strings) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::click());
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let painter = ui.painter();

    painter.rect_filled(
        rect,
        CornerRadius::same(14),
        glass(7 + (12.0 * hover) as u8),
    );
    let check = Rect::from_center_size(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        vec2(20.0, 20.0),
    );
    theme::check_box(painter, check, file.selected);

    let tag = if file.system_level {
        Some(strings.needs_admin)
    } else if !file.exact {
        Some(strings.name_match)
    } else {
        None
    };
    let tag_width = tag.map_or(0.0, |text| {
        painter
            .layout_no_wrap(text.to_owned(), FontId::proportional(11.0), WARNING)
            .size()
            .x
            + 16.0
    });
    let right_reserved = 110.0 + if tag.is_some() { tag_width + 16.0 } else { 0.0 };
    let text_left = rect.left() + 54.0;
    let text_width = rect.width() - 54.0 - right_reserved;

    let title = file
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.path.display().to_string());
    painter.text(
        Pos2::new(text_left, rect.top() + 21.0),
        Align2::LEFT_CENTER,
        ellipsize(&title, (text_width / 8.5) as usize),
        FontId::proportional(14.0),
        TEXT,
    );
    let sub = format!(
        "{} · {}",
        strings.file_kind(file.kind),
        shorten_home(&file.path.display().to_string())
    );
    painter.text(
        Pos2::new(text_left, rect.top() + 42.0),
        Align2::LEFT_CENTER,
        ellipsize(&sub, (text_width / 6.4) as usize),
        FontId::proportional(11.5),
        TEXT_FAINT,
    );

    painter.text(
        Pos2::new(rect.right() - 18.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format_bytes(file.bytes),
        FontId::proportional(15.0),
        if file.selected { TEXT } else { TEXT_DIM },
    );
    if let Some(tag) = tag {
        let pill = Rect::from_center_size(
            Pos2::new(
                rect.right() - 18.0 - 70.0 - tag_width / 2.0,
                rect.center().y,
            ),
            vec2(tag_width, 22.0),
        );
        painter.rect_filled(pill, CornerRadius::same(11), WARNING.gamma_multiply(0.16));
        painter.text(
            pill.center(),
            Align2::CENTER_CENTER,
            tag,
            FontId::proportional(11.0),
            WARNING,
        );
    }

    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        file.selected = !file.selected;
    }
}

#[cfg(test)]
mod confirm_dialog_layout_tests {
    use super::*;
    use crate::theme::{self, dialog_action_row};
    use egui::{Context, RawInput, vec2};

    #[test]
    fn confirm_and_cancel_stay_aligned_when_dialog_row_has_extra_height() {
        let ctx = Context::default();
        theme::apply(&ctx);
        crate::fonts::install(&ctx);

        let mut cancel = Rect::NOTHING;
        let mut confirm = Rect::NOTHING;
        let mut input = RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Default::default(), vec2(1080.0, 720.0)));
        let mut output = ctx.run_ui(input, |ui| {
            ui.set_width(380.0);
            ui.set_min_height(220.0);
            let (cancel_response, confirm_response) =
                dialog_action_row(ui, "Cancel", "Confirm uninstall");
            cancel = cancel_response.rect;
            confirm = confirm_response.rect;
        });
        output.textures_delta.clear();

        assert!(
            (cancel.center().y - confirm.center().y).abs() < 0.5,
            "Cancel {cancel:?} and Confirm {confirm:?} should share the same vertical center"
        );
        assert!(
            (cancel.top() - confirm.top()).abs() < 0.5,
            "Cancel {cancel:?} and Confirm {confirm:?} should share the same top edge"
        );
    }
}
