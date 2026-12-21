use crate::theme::{
    self, ACCENT_A, ACCENT_B, TEXT, TEXT_DIM, TEXT_FAINT, WARNING, glass, ghost_button,
    primary_button,
};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use sweep_core::{
    Category, CleanReport, DiskOverview, ScanItem, ScanProgress, ScanReport, disk_overview,
    format_bytes,
};

mod uninstall_view;

use uninstall_view::UninstallState;

const CATEGORIES: [Category; 5] = [
    Category::Cache,
    Category::Log,
    Category::Trash,
    Category::Developer,
    Category::Package,
];
const TOAST_SECONDS: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Nav {
    Overview,
    Category(Category),
    Uninstall,
}

enum ScanEvent {
    Progress(ScanProgress),
    Finished(ScanReport),
}

enum CleanEvent {
    Finished(CleanReport),
}

#[derive(Default, Clone, Copy)]
struct CategoryStats {
    total: u64,
    selected: u64,
    count: usize,
}

pub struct MacSweepApp {
    nav: Nav,
    disk: Option<DiskOverview>,
    report: Option<ScanReport>,
    progress: ScanProgress,
    scanning: bool,
    cleaning: bool,
    confirm_clean: bool,
    toast: Option<(String, f64)>,
    scan_rx: Option<Receiver<ScanEvent>>,
    clean_rx: Option<Receiver<CleanEvent>>,
    cancel: Arc<AtomicBool>,
    uninstall: UninstallState,
}

impl MacSweepApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        Self {
            nav: Nav::Overview,
            disk: disk_overview(),
            report: None,
            progress: ScanProgress::default(),
            scanning: false,
            cleaning: false,
            confirm_clean: false,
            toast: None,
            scan_rx: None,
            clean_rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            uninstall: UninstallState::default(),
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        if self.scanning || self.cleaning {
            return;
        }

        self.scanning = true;
        self.nav = Nav::Overview;
        self.report = None;
        self.progress = ScanProgress::default();
        self.cancel.store(false, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        let cancel = Arc::clone(&self.cancel);
        let ctx = ctx.clone();

        thread::spawn(move || {
            let report = sweep_core::scan_with_progress(
                |progress| {
                    let _ = tx.send(ScanEvent::Progress(progress.clone()));
                    ctx.request_repaint();
                },
                &cancel,
            );
            let _ = tx.send(ScanEvent::Finished(report));
            ctx.request_repaint();
        });
    }

    fn start_clean(&mut self, ctx: &egui::Context) {
        let Some(report) = self.report.as_ref() else {
            return;
        };
        let items: Vec<ScanItem> = report
            .items
            .iter()
            .filter(|item| item.selected)
            .cloned()
            .collect();
        self.confirm_clean = false;
        if items.is_empty() {
            return;
        }

        self.cleaning = true;
        let (tx, rx) = mpsc::channel();
        self.clean_rx = Some(rx);
        let ctx = ctx.clone();

        thread::spawn(move || {
            let result = sweep_core::clean_items(&items);
            let _ = tx.send(CleanEvent::Finished(result));
            ctx.request_repaint();
        });
    }

    fn poll_jobs(&mut self, now: f64) {
        if let Some(rx) = &self.scan_rx {
            while let Ok(event) = rx.try_recv() {
                match event {
                    ScanEvent::Progress(progress) => self.progress = progress,
                    ScanEvent::Finished(report) => {
                        self.scanning = false;
                        self.report = Some(report);
                        self.disk = disk_overview();
                    }
                }
            }
        }

        if let Some(rx) = &self.clean_rx {
            while let Ok(CleanEvent::Finished(result)) = rx.try_recv() {
                self.cleaning = false;
                let message = if result.failed == 0 {
                    format!("已释放 {}，共清理 {} 项", format_bytes(result.bytes), result.removed)
                } else {
                    format!(
                        "已释放 {}，{} 项未能清理",
                        format_bytes(result.bytes),
                        result.failed
                    )
                };
                self.toast = Some((message, now));
                if let Some(report) = self.report.as_mut() {
                    report.items.retain(|item| !item.selected);
                }
                self.disk = disk_overview();
            }
        }
    }

    fn stats(&self, category: Option<Category>) -> CategoryStats {
        let Some(report) = &self.report else {
            return CategoryStats::default();
        };
        report
            .items
            .iter()
            .filter(|item| category.is_none_or(|c| item.category == c))
            .fold(CategoryStats::default(), |mut stats, item| {
                stats.total += item.bytes;
                stats.count += 1;
                if item.selected {
                    stats.selected += item.bytes;
                }
                stats
            })
    }
}

impl eframe::App for MacSweepApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|input| input.time);
        self.poll_jobs(now);
        if let Some(message) = self.uninstall.poll(&ctx) {
            self.toast = Some((message, now));
            self.disk = disk_overview();
        }
        if self.nav == Nav::Uninstall {
            self.uninstall.ensure_loaded(&ctx);
        }
        if self.scanning || self.cleaning || self.uninstall.is_working() {
            ctx.request_repaint();
        }

        theme::paint_background(ui.painter(), ui.max_rect());

        egui::Panel::left("sidebar")
            .exact_size(248.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(Color32::from_black_alpha(70))
                    .inner_margin(Margin::symmetric(16, 22)),
            )
            .show(ui, |ui| self.draw_sidebar(ui, &ctx));

        let show_action_bar = (matches!(self.nav, Nav::Category(_)) && self.report.is_some())
            || self.has_uninstall_bar();
        if show_action_bar {
            egui::Panel::bottom("action_bar")
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().inner_margin(Margin {
                    left: 32,
                    right: 32,
                    top: 8,
                    bottom: 20,
                }))
                .show(ui, |ui| {
                    if self.nav == Nav::Uninstall {
                        self.draw_uninstall_bar(ui);
                    } else {
                        self.draw_action_bar(ui);
                    }
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::new().inner_margin(Margin::symmetric(32, 26)))
            .show(ui, |ui| match self.nav {
                Nav::Overview => self.draw_overview(ui, &ctx),
                Nav::Category(category) => self.draw_category(ui, &ctx, category),
                Nav::Uninstall => self.draw_uninstall(ui, &ctx),
            });

        if self.confirm_clean {
            self.draw_confirm(&ctx);
        }
        if self.uninstall.confirm {
            self.draw_confirm_uninstall(&ctx);
        }
        self.draw_toast(&ctx, now);
    }
}

impl MacSweepApp {
    fn draw_sidebar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        egui::Panel::bottom("sidebar_footer")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show(ui, |ui| {
                if !self.scanning && self.report.is_some() && sidebar_link(ui, "↻  重新扫描").clicked() {
                    self.start_scan(ctx);
                }
                ui.add_space(6.0);
                self.draw_disk_card(ui);
            });

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
            theme::rounded_gradient(ui.painter(), rect, 12.0, ACCENT_A, ACCENT_B);
            theme::sparkle(ui.painter(), rect.center(), 13.0, Color32::WHITE);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(2.0);
                ui.label(RichText::new("MacSweep").size(18.0).strong().color(TEXT));
                ui.label(RichText::new(platform_label()).size(12.0).color(TEXT_FAINT));
            });
        });

        ui.add_space(30.0);
        section_label(ui, "清理");
        ui.spacing_mut().item_spacing.y = 4.0;

        let total = self.report.as_ref().map(|_| self.stats(None).total);
        self.nav_item(ui, Nav::Overview, "✨", "智能扫描", ACCENT_A, total);
        for category in CATEGORIES {
            let (icon, color) = category_style(category);
            let size = self.report.as_ref().map(|_| self.stats(Some(category)).total);
            self.nav_item(ui, Nav::Category(category), icon, category.title(), color, size);
        }

        ui.add_space(14.0);
        section_label(ui, "工具");
        self.nav_item(ui, Nav::Uninstall, "🧩", "应用卸载", Color32::from_rgb(45, 212, 191), None);
    }

    fn nav_item(
        &mut self,
        ui: &mut Ui,
        value: Nav,
        icon: &str,
        label: &str,
        color: Color32,
        size: Option<u64>,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
        let selected = self.nav == value;
        let hover = ui.ctx().animate_bool(response.id, response.hovered());
        let painter = ui.painter();

        if selected {
            painter.rect_filled(rect, CornerRadius::same(12), glass(24));
            let bar = Rect::from_center_size(
                Pos2::new(rect.left() + 2.0, rect.center().y),
                vec2(3.0, 20.0),
            );
            theme::rounded_gradient(painter, bar, 1.5, ACCENT_A, ACCENT_B);
        } else if hover > 0.0 {
            painter.rect_filled(rect, CornerRadius::same(12), glass((12.0 * hover) as u8));
        }

        theme::icon_badge(
            painter,
            Pos2::new(rect.left() + 24.0, rect.center().y),
            14.0,
            color,
            icon,
        );
        painter.text(
            Pos2::new(rect.left() + 48.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(14.0),
            if selected { TEXT } else { TEXT_DIM },
        );
        if let Some(size) = size {
            painter.text(
                Pos2::new(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                format_bytes(size),
                FontId::proportional(12.0),
                TEXT_FAINT,
            );
        }

        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.nav = value;
        }
    }

    fn draw_disk_card(&self, ui: &mut Ui) {
        let Some(disk) = &self.disk else {
            return;
        };
        Frame::new()
            .fill(glass(10))
            .stroke(theme::border())
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("💾").size(14.0).color(TEXT_DIM));
                    ui.label(RichText::new("系统磁盘").size(13.0).color(TEXT_DIM));
                });
                ui.label(
                    RichText::new(format!("{} 可用", format_bytes(disk.available_bytes)))
                        .size(17.0)
                        .strong()
                        .color(TEXT),
                );
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                let used = disk.used_bytes() as f32 / disk.total_bytes.max(1) as f32;
                theme::progress_bar(ui.painter(), rect, used);
                ui.label(
                    RichText::new(format!(
                        "已用 {} / 共 {}",
                        format_bytes(disk.used_bytes()),
                        format_bytes(disk.total_bytes)
                    ))
                    .size(11.5)
                    .color(TEXT_FAINT),
                );
            });
    }

    fn draw_overview(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.scanning {
            self.draw_scanning(ui);
        } else if self.report.is_none() {
            self.draw_welcome(ui, ctx);
        } else {
            self.draw_results(ui, ctx);
        }
    }

    fn draw_welcome(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let top = ((ui.available_height() - 470.0) / 2.0).max(12.0);
        ui.vertical_centered(|ui| {
            ui.add_space(top);
            ui.label(RichText::new("让你的电脑焕然一新").size(30.0).strong().color(TEXT));
            ui.add_space(4.0);
            ui.label(
                RichText::new("一键找出缓存、日志、废纸篓和开发者垃圾，预览后再安全清理。")
                    .size(14.0)
                    .color(TEXT_DIM),
            );
            ui.add_space(34.0);
            if scan_orb(ui, "扫描", None, false).clicked() {
                self.start_scan(ctx);
            }
            ui.add_space(34.0);
            feature_chips(
                ui,
                &[
                    ("🛡", "删除前逐项预览"),
                    ("↩", "默认移到废纸篓"),
                    ("⚡", "秒级完成扫描"),
                ],
            );
        });
    }

    fn draw_scanning(&self, ui: &mut Ui) {
        let top = ((ui.available_height() - 440.0) / 2.0).max(12.0);
        let fraction = if self.progress.rules_total == 0 {
            0.0
        } else {
            self.progress.rules_done as f32 / self.progress.rules_total as f32
        };
        ui.vertical_centered(|ui| {
            ui.add_space(top);
            ui.label(RichText::new("正在扫描…").size(28.0).strong().color(TEXT));
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("已发现 {} 可回收空间", format_bytes(self.progress.bytes_found)))
                    .size(14.0)
                    .color(TEXT_DIM),
            );
            ui.add_space(34.0);
            scan_orb(ui, &format!("{:.0}%", fraction * 100.0), Some(fraction), true);
            ui.add_space(28.0);
            ui.scope(|ui| {
                ui.set_max_width(560.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(shorten_home(&self.progress.current_path))
                            .size(12.0)
                            .color(TEXT_FAINT),
                    )
                    .truncate(),
                );
            });
        });
    }

    fn draw_results(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let all = self.stats(None);
        let selected_count = self
            .report
            .as_ref()
            .map(|report| report.items.iter().filter(|item| item.selected).count())
            .unwrap_or(0);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new("扫描完成，可回收").size(14.0).color(TEXT_DIM));
                ui.label(RichText::new(format_bytes(all.total)).size(46.0).strong().color(TEXT));
                ui.label(
                    RichText::new(format!(
                        "共 {} 项，已默认勾选 {} 项安全内容",
                        all.count, selected_count
                    ))
                    .size(13.0)
                    .color(TEXT_FAINT),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.cleaning {
                    "清理中…".to_owned()
                } else {
                    format!("清理 {}", format_bytes(all.selected))
                };
                let enabled = all.selected > 0 && !self.cleaning;
                if primary_button(ui, &label, enabled).clicked() {
                    self.confirm_clean = true;
                }
                if ghost_button(ui, "重新扫描", !self.cleaning).clicked() {
                    self.start_scan(ctx);
                }
            });
        });

        ui.add_space(26.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section_label(ui, "分类");
                self.draw_category_cards(ui);
                ui.add_space(22.0);
                section_label(ui, "占用最大的项目");
                if let Some(report) = self.report.as_mut() {
                    for item in report.items.iter_mut().take(8) {
                        item_row(ui, item);
                    }
                }
                ui.add_space(12.0);
            });
    }

    fn draw_category_cards(&mut self, ui: &mut Ui) {
        const COLUMNS: usize = 3;
        let gap = 14.0;
        let width = (ui.available_width() - gap * (COLUMNS as f32 - 1.0)) / COLUMNS as f32;
        for row in CATEGORIES.chunks(COLUMNS) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &category in row {
                    let stats = self.stats(Some(category));
                    if category_card(ui, category, stats, width).clicked() {
                        self.nav = Nav::Category(category);
                    }
                }
            });
            ui.add_space(gap - 8.0);
        }
    }

    fn draw_category(&mut self, ui: &mut Ui, ctx: &egui::Context, category: Category) {
        let (icon, color) = category_style(category);
        let stats = self.stats(Some(category));

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            theme::icon_badge(ui.painter(), rect.center(), 26.0, color, icon);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(4.0);
                ui.label(RichText::new(category.title()).size(24.0).strong().color(TEXT));
                ui.label(RichText::new(category.hint()).size(13.0).color(TEXT_DIM));
            });
            if self.report.is_some() && stats.count > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let all_selected = self.report.as_ref().is_some_and(|report| {
                        report
                            .items
                            .iter()
                            .filter(|item| item.category == category)
                            .all(|item| item.selected)
                    });
                    let label = if all_selected { "全不选" } else { "全选" };
                    if ghost_button(ui, label, true).clicked()
                        && let Some(report) = self.report.as_mut()
                    {
                        for item in report.items.iter_mut().filter(|i| i.category == category) {
                            item.selected = !all_selected;
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format_bytes(stats.total))
                            .size(22.0)
                            .strong()
                            .color(TEXT),
                    );
                });
            }
        });
        ui.add_space(20.0);

        if self.report.is_none() {
            empty_state(ui, "🔍", "还没有扫描结果", "先扫描一次，就能看到这个分类下的可回收内容。");
            ui.vertical_centered(|ui| {
                if primary_button(ui, "开始扫描", !self.scanning).clicked() {
                    self.start_scan(ctx);
                }
            });
            return;
        }
        if stats.count == 0 {
            empty_state(ui, "✨", "这里很干净", "这个分类下没有需要清理的内容。");
            return;
        }

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(report) = self.report.as_mut() {
                    for item in report.items.iter_mut().filter(|i| i.category == category) {
                        item_row(ui, item);
                    }
                }
            });
    }

    fn draw_action_bar(&mut self, ui: &mut Ui) {
        let all = self.stats(None);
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
                        ui.label(RichText::new("已选择").size(12.0).color(TEXT_FAINT));
                        ui.label(
                            RichText::new(format_bytes(all.selected))
                                .size(18.0)
                                .strong()
                                .color(TEXT),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if self.cleaning { "清理中…" } else { "清理所选" };
                        if primary_button(ui, label, all.selected > 0 && !self.cleaning).clicked() {
                            self.confirm_clean = true;
                        }
                    });
                });
            });
    }

    fn draw_confirm(&mut self, ctx: &egui::Context) {
        let selected = self.stats(None).selected;
        let has_permanent = self.report.as_ref().is_some_and(|report| {
            report
                .items
                .iter()
                .any(|item| item.selected && item.clean_mode == sweep_core::CleanMode::Permanent)
        });

        egui::Modal::new(egui::Id::unique("confirm_clean"))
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
                    ui.label(RichText::new("确认清理").size(20.0).strong().color(TEXT));
                    ui.add_space(2.0);
                    ui.label(RichText::new(format_bytes(selected)).size(34.0).strong().color(TEXT));
                    ui.label(
                        RichText::new("普通缓存会移到废纸篓，可随时恢复")
                            .size(13.0)
                            .color(TEXT_DIM),
                    );
                    if has_permanent {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("⚠ 包含废纸篓内容，这部分将被永久删除")
                                .size(13.0)
                                .color(WARNING),
                        );
                    }
                    ui.add_space(22.0);
                });
                ui.columns(2, |columns| {
                    columns[0].with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, "取消", true).clicked() {
                            self.confirm_clean = false;
                        }
                    });
                    if primary_button(&mut columns[1], "确认清理", true).clicked() {
                        self.start_clean(ctx);
                    }
                });
            });
    }

    fn draw_toast(&mut self, ctx: &egui::Context, now: f64) {
        let Some((message, shown_at)) = &self.toast else {
            return;
        };
        if now - shown_at > TOAST_SECONDS {
            self.toast = None;
            return;
        }
        ctx.request_repaint();
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(124.0, -32.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::DIALOG)
                    .stroke(theme::border())
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::symmetric(20, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("✔").size(15.0).color(ACCENT_A));
                            ui.label(RichText::new(message).size(14.0).color(TEXT));
                        });
                    });
            });
    }
}

fn scan_orb(ui: &mut Ui, label: &str, progress: Option<f32>, spinning: bool) -> egui::Response {
    let clickable = progress.is_none();
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(240.0, 240.0), sense);
    let hover = ui.ctx().animate_bool(response.id, clickable && response.hovered());
    let painter = ui.painter();
    let center = rect.center();

    for step in 0..8 {
        painter.circle_filled(
            center,
            92.0 + step as f32 * 3.5 + hover * 6.0,
            ACCENT_B.gamma_multiply(0.035),
        );
    }
    painter.circle_stroke(center, 112.0, Stroke::new(3.0, glass(18)));
    theme::gradient_circle(painter, center, 88.0 + hover * 4.0, ACCENT_A, ACCENT_B);
    painter.circle_filled(center + vec2(-18.0, -26.0), 46.0, glass(10));

    if let Some(fraction) = progress {
        theme::arc(
            painter,
            center,
            112.0,
            theme::ARC_TOP,
            std::f32::consts::TAU * fraction.max(0.01),
            Stroke::new(4.0, Color32::WHITE),
        );
    }
    if spinning {
        let time = ui.input(|input| input.time) as f32;
        theme::arc(
            painter,
            center,
            100.0,
            time * 3.0,
            1.1,
            Stroke::new(2.0, glass(120)),
        );
    }

    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(30.0),
        Color32::WHITE,
    );

    if clickable {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

fn feature_chips(ui: &mut Ui, chips: &[(&str, &str)]) {
    let chip_width = 168.0;
    let gap = 12.0;
    let total = chips.len() as f32 * chip_width + (chips.len() as f32 - 1.0) * gap;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let painter = ui.painter();
    let mut left = row.center().x - total / 2.0;
    for (icon, text) in chips {
        let rect = Rect::from_min_size(Pos2::new(left, row.top()), vec2(chip_width, 40.0));
        painter.rect_filled(rect, CornerRadius::same(20), glass(12));
        painter.rect_stroke(rect, CornerRadius::same(20), theme::border(), StrokeKind::Inside);
        painter.text(
            Pos2::new(rect.left() + 22.0, rect.center().y),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(14.0),
            ACCENT_A,
        );
        painter.text(
            Pos2::new(rect.left() + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(13.0),
            TEXT_DIM,
        );
        left += chip_width + gap;
    }
}

fn category_card(ui: &mut Ui, category: Category, stats: CategoryStats, width: f32) -> egui::Response {
    let (icon, color) = category_style(category);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 118.0), Sense::click());
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(16), glass(10 + (10.0 * hover) as u8));
    painter.rect_stroke(
        rect,
        CornerRadius::same(16),
        Stroke::new(1.0, glass(22).lerp_to_gamma(color.gamma_multiply(0.6), hover)),
        StrokeKind::Inside,
    );
    theme::icon_badge(
        painter,
        Pos2::new(rect.left() + 34.0, rect.top() + 34.0),
        18.0,
        color,
        icon,
    );
    painter.text(
        Pos2::new(rect.right() - 16.0, rect.top() + 34.0),
        Align2::RIGHT_CENTER,
        format!("{} 项", stats.count),
        FontId::proportional(12.0),
        TEXT_FAINT,
    );
    painter.text(
        Pos2::new(rect.left() + 16.0, rect.top() + 72.0),
        Align2::LEFT_CENTER,
        category.title(),
        FontId::proportional(14.0),
        TEXT_DIM,
    );
    painter.text(
        Pos2::new(rect.left() + 16.0, rect.top() + 98.0),
        Align2::LEFT_CENTER,
        format_bytes(stats.total),
        FontId::proportional(20.0),
        TEXT,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn item_row(ui: &mut Ui, item: &mut ScanItem) {
    let (icon, color) = category_style(item.category);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(14), glass(7 + (12.0 * hover) as u8));
    let check = Rect::from_center_size(Pos2::new(rect.left() + 26.0, rect.center().y), vec2(20.0, 20.0));
    theme::check_box(painter, check, item.selected);
    theme::icon_badge(
        painter,
        Pos2::new(rect.left() + 68.0, rect.center().y),
        17.0,
        color,
        icon,
    );

    let text_left = rect.left() + 96.0;
    let text_width = rect.width() - 96.0 - 120.0;
    painter.text(
        Pos2::new(text_left, rect.top() + 21.0),
        Align2::LEFT_CENTER,
        ellipsize(&item.title, (text_width / 8.5) as usize),
        FontId::proportional(14.0),
        TEXT,
    );
    painter.text(
        Pos2::new(text_left, rect.top() + 42.0),
        Align2::LEFT_CENTER,
        ellipsize(&shorten_home(&item.path.display().to_string()), (text_width / 6.4) as usize),
        FontId::proportional(11.5),
        TEXT_FAINT,
    );
    painter.text(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format_bytes(item.bytes),
        FontId::proportional(15.0),
        if item.selected { TEXT } else { TEXT_DIM },
    );

    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        item.selected = !item.selected;
    }
}

fn empty_state(ui: &mut Ui, icon: &str, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(70.0);
        let (rect, _) = ui.allocate_exact_size(vec2(80.0, 80.0), Sense::hover());
        theme::icon_badge(ui.painter(), rect.center(), 36.0, ACCENT_B, icon);
        ui.add_space(12.0);
        ui.label(RichText::new(title).size(20.0).strong().color(TEXT));
        ui.label(RichText::new(hint).size(13.0).color(TEXT_DIM));
        ui.add_space(20.0);
    });
}

fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(TEXT_FAINT));
    ui.add_space(2.0);
}

fn sidebar_link(ui: &mut Ui, text: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), glass(8 + (14.0 * hover) as u8));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        TEXT_DIM,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn category_style(category: Category) -> (&'static str, Color32) {
    match category {
        Category::Cache => ("🗄", Color32::from_rgb(96, 165, 250)),
        Category::Log => ("📄", Color32::from_rgb(251, 191, 36)),
        Category::Trash => ("🗑", Color32::from_rgb(248, 113, 113)),
        Category::Developer => ("🛠", Color32::from_rgb(167, 139, 250)),
        Category::Package => ("📦", Color32::from_rgb(52, 211, 153)),
    }
}

fn shorten_home(path: &str) -> String {
    match std::env::home_dir() {
        Some(home) => {
            let home = home.display().to_string();
            match path.strip_prefix(&home) {
                Some(rest) => format!("~{rest}"),
                None => path.to_owned(),
            }
        }
        None => path.to_owned(),
    }
}

fn ellipsize(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars || max_chars < 8 {
        return text.to_owned();
    }
    let head = max_chars * 3 / 5;
    let tail = max_chars - head - 1;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

fn platform_label() -> &'static str {
    match sweep_core::current_platform() {
        sweep_core::PlatformKind::MacOs => "macOS 清理工具",
        sweep_core::PlatformKind::Linux => "Linux 清理工具",
        sweep_core::PlatformKind::Other => "跨平台清理工具",
    }
}
