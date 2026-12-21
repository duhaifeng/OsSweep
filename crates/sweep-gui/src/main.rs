mod app;
mod fonts;
mod theme;

use app::MacSweepApp;

fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--scan") {
        print_scan();
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([880.0, 560.0])
            .with_title("MacSweep"),
        centered: true,
        system_font_fallback: true,
        ..Default::default()
    };

    eframe::run_native(
        "MacSweep",
        options,
        Box::new(|cc| {
            fonts::install(&cc.egui_ctx);
            Ok(Box::new(MacSweepApp::new(cc)))
        }),
    )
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
