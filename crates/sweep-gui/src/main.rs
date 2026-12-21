mod app;
mod app_icon;
mod flags;
mod fonts;
mod glyph;
mod i18n;
mod icons;
mod theme;

use app::OsSweepApp;
use i18n::Strings;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cli_lang, rest) = take_lang_flag(&args);
    let locale = i18n::resolve(cli_lang.as_deref());
    let strings = locale.strings();

    if rest.iter().any(|arg| arg == "--scan") {
        print_scan(strings);
        return Ok(());
    }

    if let Some(index) = rest.iter().position(|arg| arg == "--analyze") {
        print_analysis(strings, rest.get(index + 1).map(String::as_str));
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1080.0, 720.0])
        .with_min_inner_size([880.0, 560.0])
        .with_title("OsSweep");
    if let Some(icon) = app_icon::window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        system_font_fallback: true,
        ..Default::default()
    };

    eframe::run_native(
        "OsSweep",
        options,
        Box::new(move |cc| {
            fonts::install(&cc.egui_ctx);
            Ok(Box::new(OsSweepApp::new(cc, locale)))
        }),
    )
}

fn take_lang_flag(args: &[String]) -> (Option<String>, Vec<String>) {
    let mut lang = None;
    let mut rest = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--lang" {
            lang = args.get(index + 1).cloned();
            index += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--lang=") {
            lang = Some(value.to_owned());
            index += 1;
            continue;
        }
        rest.push(arg.clone());
        index += 1;
    }
    (lang, rest)
}

/// `--analyze [应用名]`：无界面地列出应用，或分析某个应用的残留数据。
fn print_analysis(strings: &Strings, query: Option<&str>) {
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
    let Some(app) = apps
        .iter()
        .find(|app| app.name.to_lowercase().contains(&needle))
    else {
        println!("{}", Strings::fill(strings.cli_app_not_found, &[query]));
        return;
    };
    let analysis = sweep_core::analyze_app(app, &apps);
    println!(
        "{}",
        Strings::fill(
            strings.cli_analysis_summary,
            &[
                &app.name,
                app.id.as_deref().unwrap_or("-"),
                &sweep_core::format_bytes(analysis.total_bytes()),
                &sweep_core::format_bytes(analysis.selected_bytes()),
            ],
        )
    );
    for file in &analysis.files {
        println!(
            "[{}] {:>10}  {:<22} {}{}",
            if file.selected { "x" } else { " " },
            sweep_core::format_bytes(file.bytes),
            strings.file_kind(file.kind),
            file.path.display(),
            if file.exact {
                ""
            } else {
                strings.cli_name_match
            }
        );
    }
}

fn print_scan(strings: &Strings) {
    let report = sweep_core::scan();
    println!(
        "{}",
        Strings::fill(
            strings.cli_scan_summary,
            &[
                &report.items.len().to_string(),
                &sweep_core::format_bytes(report.total_bytes()),
                &report.skipped.to_string(),
                &report.elapsed_ms.to_string(),
            ],
        )
    );
    for item in report.items.iter().take(20) {
        println!(
            "{:>10}  {:<18}  {}",
            sweep_core::format_bytes(item.bytes),
            strings.category_title(item.category),
            item.path.display()
        );
    }
}
