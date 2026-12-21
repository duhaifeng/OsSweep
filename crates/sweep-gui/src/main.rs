mod app;
mod fonts;
mod glyph;
mod icons;
mod theme;

use app::OsSweepApp;

fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--scan") {
        print_scan();
        return Ok(());
    }

    let args: Vec<String> = std::env::args().collect();
    if let Some(index) = args.iter().position(|arg| arg == "--analyze") {
        print_analysis(args.get(index + 1).map(String::as_str));
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([880.0, 560.0])
            .with_title("OsSweep"),
        centered: true,
        system_font_fallback: true,
        ..Default::default()
    };

    eframe::run_native(
        "OsSweep",
        options,
        Box::new(|cc| {
            fonts::install(&cc.egui_ctx);
            Ok(Box::new(OsSweepApp::new(cc)))
        }),
    )
}

/// `--analyze [应用名]`：无界面地列出应用，或分析某个应用的残留数据。
fn print_analysis(query: Option<&str>) {
    let apps = sweep_core::list_installed_apps();
    let Some(query) = query else {
        for app in &apps {
            println!(
                "{:>10}  {}  ({})",
                sweep_core::format_bytes(app.total_bytes),
                app.name,
                app.id.as_deref().unwrap_or("-")
            );
        }
        return;
    };

    let needle = query.to_lowercase();
    let Some(app) = apps.iter().find(|app| app.name.to_lowercase().contains(&needle)) else {
        println!("没有找到应用: {query}");
        return;
    };
    let analysis = sweep_core::analyze_app(app, &apps);
    println!(
        "{} {} — 共 {}，默认勾选 {}",
        app.name,
        app.id.as_deref().unwrap_or("-"),
        sweep_core::format_bytes(analysis.total_bytes()),
        sweep_core::format_bytes(analysis.selected_bytes())
    );
    for file in &analysis.files {
        println!(
            "[{}] {:>10}  {:<8} {}{}",
            if file.selected { "x" } else { " " },
            sweep_core::format_bytes(file.bytes),
            file.kind.title(),
            file.path.display(),
            if file.exact { "" } else { "  (按名称匹配)" }
        );
    }
}

fn print_scan() {
    let report = sweep_core::scan();
    println!(
        "found {} items, {}, skipped {}, {} ms",
        report.items.len(),
        sweep_core::format_bytes(report.total_bytes()),
        report.skipped,
        report.elapsed_ms
    );
    for item in report.items.iter().take(20) {
        println!(
            "{:>10}  {:<8}  {}",
            sweep_core::format_bytes(item.bytes),
            item.category.title(),
            item.path.display()
        );
    }
}
