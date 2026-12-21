//! 界面语言：首次启动跟随系统，之后记住手动选择。

use std::fs;
use std::path::PathBuf;
use sweep_core::{AppFileKind, Category, PlatformKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    En,
    ZhHans,
}

impl Locale {
    pub fn toggle(self) -> Self {
        match self {
            Self::En => Self::ZhHans,
            Self::ZhHans => Self::En,
        }
    }

    pub fn parse(tag: &str) -> Option<Self> {
        let tag = tag.trim().replace('_', "-").to_ascii_lowercase();
        if tag.is_empty() || tag == "c" || tag == "posix" {
            return None;
        }
        if tag == "en" || tag.starts_with("en-") || tag.starts_with("english") {
            return Some(Self::En);
        }
        if tag == "zh" || tag.starts_with("zh-") || tag.starts_with("chinese") {
            return Some(Self::ZhHans);
        }
        None
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::ZhHans => "简体中文",
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Self::En => &EN,
            Self::ZhHans => &ZH_HANS,
        }
    }
}

pub struct Strings {
    pub language: &'static str,
    pub rescan: &'static str,
    pub clean_section: &'static str,
    pub smart_scan: &'static str,
    pub uninstall: &'static str,
    pub system_disk: &'static str,
    pub available: &'static str,
    pub used_of_total: &'static str,
    pub welcome_title: &'static str,
    pub welcome_subtitle: &'static str,
    pub scan: &'static str,
    pub feature_preview: &'static str,
    pub feature_trash: &'static str,
    pub feature_fast: &'static str,
    pub scanning: &'static str,
    pub found_reclaimable: &'static str,
    pub scan_done: &'static str,
    pub scan_summary: &'static str,
    pub cleaning: &'static str,
    pub clean_size: &'static str,
    pub categories: &'static str,
    pub largest_items: &'static str,
    pub select_all: &'static str,
    pub select_none: &'static str,
    pub no_scan_title: &'static str,
    pub no_scan_hint: &'static str,
    pub start_scan: &'static str,
    pub category_empty_title: &'static str,
    pub category_empty_hint: &'static str,
    pub selected: &'static str,
    pub clean_selected: &'static str,
    pub confirm_clean: &'static str,
    pub confirm_clean_hint: &'static str,
    pub cancel: &'static str,
    pub item_count: &'static str,
    pub platform_macos: &'static str,
    pub platform_linux: &'static str,
    pub platform_other: &'static str,
    pub cleaned: &'static str,
    pub cleaned_partial: &'static str,
    pub category_cache: &'static str,
    pub category_log: &'static str,
    pub category_developer: &'static str,
    pub category_package: &'static str,
    pub hint_cache: &'static str,
    pub hint_log: &'static str,
    pub hint_developer: &'static str,
    pub hint_package: &'static str,
    pub loading_apps: &'static str,
    pub installed_apps: &'static str,
    pub search_apps: &'static str,
    pub analyzing_app: &'static str,
    pub pick_app_title: &'static str,
    pub pick_app_hint: &'static str,
    pub total_usage: &'static str,
    pub app_running: &'static str,
    pub system_package_hint: &'static str,
    pub package_remove_hint: &'static str,
    pub package_remove_confirm: &'static str,
    pub no_app_files_title: &'static str,
    pub no_app_files_hint: &'static str,
    pub exact_matches: &'static str,
    pub name_matches: &'static str,
    pub uninstalling: &'static str,
    pub uninstall_selected: &'static str,
    pub uninstall_named: &'static str,
    pub uninstall_confirm_hint: &'static str,
    pub uninstall_system_warning: &'static str,
    pub confirm_uninstall: &'static str,
    pub sort_by_name: &'static str,
    pub sort_by_size: &'static str,
    pub needs_admin: &'static str,
    pub name_match: &'static str,
    pub uninstalled: &'static str,
    pub uninstalled_partial: &'static str,
    pub kind_bundle: &'static str,
    pub kind_support: &'static str,
    pub kind_cache: &'static str,
    pub kind_preferences: &'static str,
    pub kind_logs: &'static str,
    pub kind_container: &'static str,
    pub kind_saved_state: &'static str,
    pub kind_web_data: &'static str,
    pub kind_launch_item: &'static str,
    pub kind_config: &'static str,
    pub kind_hidden: &'static str,
    pub cli_app_not_found: &'static str,
    pub cli_analysis_summary: &'static str,
    pub cli_name_match: &'static str,
    pub cli_scan_summary: &'static str,
}

impl Strings {
    pub fn fill(template: &str, args: &[&str]) -> String {
        let mut out = template.to_owned();
        for arg in args {
            out = out.replacen("{}", arg, 1);
        }
        out
    }

    pub fn category_title(&self, category: Category) -> &'static str {
        match category {
            Category::Cache => self.category_cache,
            Category::Log => self.category_log,
            Category::Developer => self.category_developer,
            Category::Package => self.category_package,
        }
    }

    pub fn category_hint(&self, category: Category) -> &'static str {
        match category {
            Category::Cache => self.hint_cache,
            Category::Log => self.hint_log,
            Category::Developer => self.hint_developer,
            Category::Package => self.hint_package,
        }
    }

    pub fn file_kind(&self, kind: AppFileKind) -> &'static str {
        match kind {
            AppFileKind::Bundle => self.kind_bundle,
            AppFileKind::Support => self.kind_support,
            AppFileKind::Cache => self.kind_cache,
            AppFileKind::Preferences => self.kind_preferences,
            AppFileKind::Logs => self.kind_logs,
            AppFileKind::Container => self.kind_container,
            AppFileKind::SavedState => self.kind_saved_state,
            AppFileKind::WebData => self.kind_web_data,
            AppFileKind::LaunchItem => self.kind_launch_item,
            AppFileKind::Config => self.kind_config,
            AppFileKind::Hidden => self.kind_hidden,
        }
    }

    pub fn platform_label(&self, platform: PlatformKind) -> &'static str {
        match platform {
            PlatformKind::MacOs => self.platform_macos,
            PlatformKind::Linux => self.platform_linux,
            PlatformKind::Other => self.platform_other,
        }
    }
}

const EN: Strings = Strings {
    language: "Language",
    rescan: "Rescan",
    clean_section: "Clean",
    smart_scan: "Smart Scan",
    uninstall: "Uninstall",
    system_disk: "System Disk",
    available: "{} available",
    used_of_total: "{} used of {}",
    welcome_title: "Give your computer a fresh start",
    welcome_subtitle: "Find caches, logs, and developer leftovers, preview them, then clean safely.",
    scan: "Scan",
    feature_preview: "Preview every item first",
    feature_trash: "Moved to Trash by default",
    feature_fast: "Scan finishes in seconds",
    scanning: "Scanning…",
    found_reclaimable: "Found {} of reclaimable space",
    scan_done: "Scan complete, reclaimable",
    scan_summary: "{} items, {} safe items selected by default",
    cleaning: "Cleaning…",
    clean_size: "Clean {}",
    categories: "Categories",
    largest_items: "Largest items",
    select_all: "Select all",
    select_none: "Select none",
    no_scan_title: "No scan results yet",
    no_scan_hint: "Run a scan to see reclaimable items in this category.",
    start_scan: "Start scan",
    category_empty_title: "This category is clean",
    category_empty_hint: "There is nothing to clean here.",
    selected: "Selected",
    clean_selected: "Clean selected",
    confirm_clean: "Confirm cleanup",
    confirm_clean_hint: "Items go to the Trash and can be restored later",
    cancel: "Cancel",
    item_count: "{} items",
    platform_macos: "macOS cleaner",
    platform_linux: "Linux cleaner",
    platform_other: "Cross-platform cleaner",
    cleaned: "Freed {}, cleaned {} items",
    cleaned_partial: "Freed {}, {} items could not be cleaned",
    category_cache: "System caches",
    category_log: "Logs",
    category_developer: "Developer caches",
    category_package: "Package caches",
    hint_cache: "Rebuildable caches created by apps and the system",
    hint_log: "Old logs that are safe to remove",
    hint_developer: "Build output and toolchain caches that will be regenerated",
    hint_package: "Download caches from npm, Cargo, Homebrew, and similar tools",
    loading_apps: "Reading installed apps…",
    installed_apps: "{} apps installed",
    search_apps: "Search apps",
    analyzing_app: "Analyzing leftover files for {}…",
    pick_app_title: "Select an app",
    pick_app_hint: "Choose an app on the left to inspect its bundle and leftover files.",
    total_usage: "Total size",
    app_running: "This app is running. Quit it first, then come back to uninstall.",
    system_package_hint: "This app is not registered with a package manager. Only its user data can be cleaned here.",
    package_remove_hint: "The app itself will be removed with {}. Selected user data goes to the Trash.",
    package_remove_confirm: "The app itself will be removed with {} and cannot be restored from the Trash.",
    no_app_files_title: "No related files found",
    no_app_files_hint: "This app has nothing to clean.",
    exact_matches: "Definitely belongs to this app",
    name_matches: "Possibly related (matched by name, left unchecked)",
    uninstalling: "Uninstalling…",
    uninstall_selected: "Uninstall selected",
    uninstall_named: "Uninstall {}",
    uninstall_confirm_hint: "{} items will go to the Trash and can be restored later",
    uninstall_system_warning: "Includes system-level files that may fail without administrator rights",
    confirm_uninstall: "Confirm uninstall",
    sort_by_name: "By name",
    sort_by_size: "By size",
    needs_admin: "Admin",
    name_match: "Name match",
    uninstalled: "Uninstalled {}, freed {}",
    uninstalled_partial: "{} was only partly uninstalled; {} items could not be removed (administrator rights may be required)",
    kind_bundle: "App bundle",
    kind_support: "Application Support",
    kind_cache: "Caches",
    kind_preferences: "Preferences",
    kind_logs: "Logs",
    kind_container: "Sandbox container",
    kind_saved_state: "Saved window state",
    kind_web_data: "Web data",
    kind_launch_item: "Launch item",
    kind_config: "Configuration",
    kind_hidden: "Hidden folder",
    cli_app_not_found: "No app found: {}",
    cli_analysis_summary: "{} {} — total {}, selected by default {}",
    cli_name_match: "  (matched by name)",
    cli_scan_summary: "found {} items, {}, skipped {}, {} ms",
};

const ZH_HANS: Strings = Strings {
    language: "语言",
    rescan: "重新扫描",
    clean_section: "清理",
    smart_scan: "智能扫描",
    uninstall: "应用卸载",
    system_disk: "系统磁盘",
    available: "{} 可用",
    used_of_total: "已用 {} / 共 {}",
    welcome_title: "让你的电脑焕然一新",
    welcome_subtitle: "一键找出缓存、日志和开发者垃圾，预览后再安全清理。",
    scan: "扫描",
    feature_preview: "删除前逐项预览",
    feature_trash: "默认移到废纸篓",
    feature_fast: "秒级完成扫描",
    scanning: "正在扫描…",
    found_reclaimable: "已发现 {} 可回收空间",
    scan_done: "扫描完成，可回收",
    scan_summary: "共 {} 项，已默认勾选 {} 项安全内容",
    cleaning: "清理中…",
    clean_size: "清理 {}",
    categories: "分类",
    largest_items: "占用最大的项目",
    select_all: "全选",
    select_none: "全不选",
    no_scan_title: "还没有扫描结果",
    no_scan_hint: "先扫描一次，就能看到这个分类下的可回收内容。",
    start_scan: "开始扫描",
    category_empty_title: "这里很干净",
    category_empty_hint: "这个分类下没有需要清理的内容。",
    selected: "已选择",
    clean_selected: "清理所选",
    confirm_clean: "确认清理",
    confirm_clean_hint: "清理的内容会移到废纸篓，可随时恢复",
    cancel: "取消",
    item_count: "{} 项",
    platform_macos: "macOS 清理工具",
    platform_linux: "Linux 清理工具",
    platform_other: "跨平台清理工具",
    cleaned: "已释放 {}，共清理 {} 项",
    cleaned_partial: "已释放 {}，{} 项未能清理",
    category_cache: "系统缓存",
    category_log: "日志",
    category_developer: "开发者缓存",
    category_package: "包管理缓存",
    hint_cache: "应用和系统产生的可重建缓存",
    hint_log: "过期日志，删除后不影响日常使用",
    hint_developer: "编译产物和工具链缓存，下次构建会重新生成",
    hint_package: "npm、Cargo、Homebrew 等下载缓存",
    loading_apps: "正在读取已安装的应用…",
    installed_apps: "已安装 {} 个应用",
    search_apps: "搜索应用",
    analyzing_app: "正在分析 {} 的残留数据…",
    pick_app_title: "选择一个应用",
    pick_app_hint: "在左侧选择应用，查看它的本体和散落在系统里的残留数据。",
    total_usage: "合计占用",
    app_running: "这个应用正在运行，请先退出，再回来卸载。",
    system_package_hint: "这个应用没有登记在包管理器里，这里只能清理它的用户数据。",
    package_remove_hint: "将使用 {} 卸载这个软件。勾选的用户数据会移到废纸篓。",
    package_remove_confirm: "软件本身会通过 {} 卸载，不能从废纸篓恢复。",
    no_app_files_title: "没有找到相关文件",
    no_app_files_hint: "这个应用没有可清理的内容。",
    exact_matches: "确定属于此应用",
    name_matches: "可能相关（按名称匹配，默认不勾选，请确认后再选）",
    uninstalling: "卸载中…",
    uninstall_selected: "卸载所选",
    uninstall_named: "卸载 {}",
    uninstall_confirm_hint: "共 {} 项，会移到废纸篓，可随时恢复",
    uninstall_system_warning: "包含系统级文件，可能因权限不足而无法移除",
    confirm_uninstall: "确认卸载",
    sort_by_name: "按名称",
    sort_by_size: "按大小",
    needs_admin: "需管理员",
    name_match: "名称匹配",
    uninstalled: "已卸载 {}，释放 {}",
    uninstalled_partial: "{} 已部分卸载，{} 项未能移除（可能需要管理员权限）",
    kind_bundle: "应用本体",
    kind_support: "应用支持文件",
    kind_cache: "缓存",
    kind_preferences: "偏好设置",
    kind_logs: "日志",
    kind_container: "沙盒容器",
    kind_saved_state: "窗口状态",
    kind_web_data: "网页数据",
    kind_launch_item: "启动项",
    kind_config: "配置文件",
    kind_hidden: "隐藏目录",
    cli_app_not_found: "没有找到应用: {}",
    cli_analysis_summary: "{} {} — 共 {}，默认勾选 {}",
    cli_name_match: "  (按名称匹配)",
    cli_scan_summary: "共 {} 项，{}，跳过 {}，{} ms",
};

pub fn resolve(cli_lang: Option<&str>) -> Locale {
    cli_lang
        .and_then(Locale::parse)
        .or_else(|| {
            std::env::var("OSSWEEP_LANG")
                .ok()
                .as_deref()
                .and_then(Locale::parse)
        })
        .or_else(load_saved)
        .unwrap_or_else(detect_system)
}

fn load_saved() -> Option<Locale> {
    let path = settings_path()?;
    let tag = fs::read_to_string(path).ok()?;
    Locale::parse(tag.trim())
}

pub fn save(locale: Locale) {
    let Some(path) = settings_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tag = match locale {
        Locale::En => "en",
        Locale::ZhHans => "zh-Hans",
    };
    let _ = fs::write(path, tag);
}

fn settings_path() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    #[cfg(target_os = "macos")]
    {
        Some(home.join("Library/Application Support/OsSweep/locale"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        Some(config.join("ossweep/locale"))
    }
}

fn detect_system() -> Locale {
    for tag in preferred_language_tags() {
        if let Some(locale) = Locale::parse(&tag) {
            return locale;
        }
    }
    Locale::En
}

fn preferred_language_tags() -> Vec<String> {
    let mut tags = Vec::new();
    #[cfg(target_os = "macos")]
    tags.extend(macos_preferred_languages());
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            tags.push(value);
        }
    }
    tags
}

#[cfg(target_os = "macos")]
fn macos_preferred_languages() -> Vec<String> {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim().trim_end_matches(',').trim_matches('"');
            (!line.is_empty() && line != "(" && line != ")").then(|| line.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_language_tags() {
        assert_eq!(Locale::parse("en_US.UTF-8"), Some(Locale::En));
        assert_eq!(Locale::parse("zh-Hans-CN"), Some(Locale::ZhHans));
        assert_eq!(Locale::parse("zh_CN"), Some(Locale::ZhHans));
        assert_eq!(Locale::parse("zh-Hant-TW"), Some(Locale::ZhHans));
        assert_eq!(Locale::parse("fr_FR"), None);
        assert_eq!(Locale::parse("C"), None);
        assert_eq!(Locale::En.toggle(), Locale::ZhHans);
        assert_eq!(Locale::ZhHans.toggle(), Locale::En);
    }

    #[test]
    fn fills_placeholders_in_order() {
        assert_eq!(
            Strings::fill("{} used of {}", &["12 GB", "256 GB"]),
            "12 GB used of 256 GB"
        );
        assert_eq!(
            Strings::fill("已用 {} / 共 {}", &["12 GB", "256 GB"]),
            "已用 12 GB / 共 256 GB"
        );
    }
}
