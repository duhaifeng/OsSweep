//! 应用卸载：列出已安装应用，并分析其散落在系统各处的残留数据。
//!
//! 匹配策略（偏保守，避免误删别的应用的数据）：
//! - 按 Bundle ID 精确匹配的文件默认勾选；
//! - 仅按应用名称匹配的文件、系统级文件默认不勾选，由用户自行确认；
//! - 如果某个文件更像是另一个已安装应用的数据（例如 `com.x.App.Pro` 与 `com.x.App`），直接排除。

use crate::clean::{CleanMode, CleanReport, clean_path};
use crate::platform::{PlatformKind, current_platform};
use crate::scan::path_size;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use sysinfo::{ProcessesToUpdate, System};

#[derive(Debug, Clone)]
pub struct InstalledApp {
    pub name: String,
    /// macOS 的 Bundle ID，或 Linux 上 .desktop 文件名（不含扩展名）。
    pub id: Option<String>,
    pub version: Option<String>,
    /// macOS 上是 `.app` 目录，Linux 上是 `.desktop` 文件。
    pub path: PathBuf,
    pub bytes: u64,
    /// 应用本体是否允许由本工具移除（Linux 系统包需要用包管理器卸载）。
    pub removable: bool,
    /// macOS 上是 `.icns` 文件；Linux 上是 `.desktop` 里的 `Icon=`（绝对路径或图标名）。
    pub icon: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppFileKind {
    Bundle,
    Support,
    Cache,
    Preferences,
    Logs,
    Container,
    SavedState,
    WebData,
    LaunchItem,
    Config,
    Hidden,
}

impl AppFileKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Bundle => "应用本体",
            Self::Support => "应用支持文件",
            Self::Cache => "缓存",
            Self::Preferences => "偏好设置",
            Self::Logs => "日志",
            Self::Container => "沙盒容器",
            Self::SavedState => "窗口状态",
            Self::WebData => "网页数据",
            Self::LaunchItem => "启动项",
            Self::Config => "配置文件",
            Self::Hidden => "隐藏目录",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppFile {
    pub kind: AppFileKind,
    pub path: PathBuf,
    pub bytes: u64,
    pub selected: bool,
    /// 通过 Bundle ID / 应用标识精确匹配；否则只是按名称猜测。
    pub exact: bool,
    /// 位于系统级目录（/Library 等），通常需要管理员权限才能删除。
    pub system_level: bool,
}

#[derive(Debug, Clone)]
pub struct AppAnalysis {
    pub app: InstalledApp,
    pub files: Vec<AppFile>,
}

impl AppAnalysis {
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }

    pub fn selected_bytes(&self) -> u64 {
        self.files
            .iter()
            .filter(|file| file.selected)
            .map(|file| file.bytes)
            .sum()
    }
}

// ───────────────────────────── 列出应用 ─────────────────────────────

pub fn list_installed_apps() -> Vec<InstalledApp> {
    let mut apps = match current_platform() {
        PlatformKind::MacOs => list_macos_apps(),
        _ => list_desktop_apps(),
    };
    apps.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    apps
}

fn list_macos_apps() -> Vec<InstalledApp> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::home_dir() {
        roots.push(home.join("Applications"));
    }

    let mut apps = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "app") {
                continue;
            }
            if let Some(mut app) = read_macos_app(&path) {
                app.bytes = path_size(&path).unwrap_or(0);
                apps.push(app);
            }
        }
    }
    apps
}

fn read_macos_app(path: &Path) -> Option<InstalledApp> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let info = plist::Value::from_file(path.join("Contents/Info.plist"))
        .ok()
        .and_then(|value| value.into_dictionary());

    let string = |key: &str| -> Option<String> {
        info.as_ref()?
            .get(key)?
            .as_string()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };

    let id = string("CFBundleIdentifier");
    // 系统自带应用受 SIP 保护，无法也不应该卸载。
    if id.as_deref().is_some_and(|id| id.starts_with("com.apple.")) {
        return None;
    }

    Some(InstalledApp {
        name: stem,
        id,
        version: string("CFBundleShortVersionString").or_else(|| string("CFBundleVersion")),
        path: path.to_owned(),
        bytes: 0,
        removable: true,
        icon: macos_icon_path(path, info.as_ref()),
    })
}

/// 按 `CFBundleIconFile` 找 `.icns`；找不到时退回 Resources 里的第一个 `.icns`。
fn macos_icon_path(app: &Path, info: Option<&plist::Dictionary>) -> Option<PathBuf> {
    let resources = app.join("Contents/Resources");
    let named = info
        .and_then(|info| info.get("CFBundleIconFile"))
        .and_then(plist::Value::as_string)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| {
            if name.to_lowercase().ends_with(".icns") {
                resources.join(name)
            } else {
                resources.join(format!("{name}.icns"))
            }
        });
    if let Some(path) = named.filter(|path| path.is_file()) {
        return Some(path);
    }
    fs::read_dir(&resources)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("icns")))
}

fn list_desktop_apps() -> Vec<InstalledApp> {
    let home = std::env::home_dir();
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Some(home) = &home {
        dirs.push(home.join(".local/share/applications"));
        dirs.push(home.join(".local/share/flatpak/exports/share/applications"));
    }

    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "desktop") {
                continue;
            }
            let Some(app) = read_desktop_entry(&path, home.as_deref()) else {
                continue;
            };
            if seen.insert(app.id.clone()) {
                apps.push(app);
            }
        }
    }
    apps
}

fn read_desktop_entry(path: &Path, home: Option<&Path>) -> Option<InstalledApp> {
    let text = fs::read_to_string(path).ok()?;
    let mut name = None;
    let mut icon = None;
    let mut is_app = false;
    let mut hidden = false;
    let mut in_entry = false;

    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(value) = line.strip_prefix("Name=") {
            name.get_or_insert_with(|| value.trim().to_owned());
        } else if let Some(value) = line.strip_prefix("Icon=") {
            icon = Some(value.trim()).filter(|v| !v.is_empty()).map(PathBuf::from);
        } else if line == "Type=Application" {
            is_app = true;
        } else if line == "NoDisplay=true" || line == "Hidden=true" {
            hidden = true;
        }
    }

    if !is_app || hidden {
        return None;
    }
    let id = path.file_stem()?.to_string_lossy().into_owned();
    Some(InstalledApp {
        name: name.filter(|name| !name.is_empty()).unwrap_or_else(|| id.clone()),
        id: Some(id),
        version: None,
        path: path.to_owned(),
        bytes: 0,
        removable: home.is_some_and(|home| path.starts_with(home)),
        icon,
    })
}

// ───────────────────────────── 分析残留 ─────────────────────────────

/// 分析一个应用的本体与全部残留数据。`installed` 用于排除属于其他应用的文件。
pub fn analyze_app(app: &InstalledApp, installed: &[InstalledApp]) -> AppAnalysis {
    let Some(home) = std::env::home_dir() else {
        return AppAnalysis {
            app: app.clone(),
            files: Vec::new(),
        };
    };
    analyze_in(app, installed, &home, &system_roots())
}

fn system_roots() -> Vec<PathBuf> {
    match current_platform() {
        PlatformKind::MacOs => vec![PathBuf::from("/Library")],
        _ => Vec::new(),
    }
}

struct Query {
    ids: Vec<String>,
    names: Vec<String>,
    /// 更长且以本应用 ID 为前缀的其他已安装应用 ID（例如 Chrome 与 Chrome Canary）。
    other_ids: Vec<String>,
}

#[derive(Clone, Copy)]
enum Matcher {
    /// 条目名与 ID / 名称匹配（Application Support、Caches 等）。
    Standard,
    /// 条目名中包含 Bundle ID（Group Containers 形如 `TEAMID.com.x.App`）。
    Contains,
    /// `~/.name` 形式的隐藏目录。
    DotDir,
}

struct Spot {
    dir: PathBuf,
    kind: AppFileKind,
    matcher: Matcher,
    system_level: bool,
}

fn analyze_in(
    app: &InstalledApp,
    installed: &[InstalledApp],
    home: &Path,
    system_roots: &[PathBuf],
) -> AppAnalysis {
    let query = build_query(app, installed);
    let mut files = Vec::new();

    if app.removable {
        files.push(AppFile {
            kind: AppFileKind::Bundle,
            path: app.path.clone(),
            bytes: if app.bytes > 0 {
                app.bytes
            } else {
                path_size(&app.path).unwrap_or(0)
            },
            selected: true,
            exact: true,
            system_level: false,
        });
    }

    let mut seen: HashSet<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
    for spot in spots(home, system_roots) {
        let Ok(entries) = fs::read_dir(&spot.dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(exact) = match_entry(&name, spot.matcher, &query) else {
                continue;
            };
            let path = entry.path();
            if !seen.insert(path.clone()) {
                continue;
            }
            let bytes = path_size(&path).unwrap_or(0);
            files.push(AppFile {
                kind: spot.kind,
                path,
                bytes,
                selected: exact && !spot.system_level,
                exact,
                system_level: spot.system_level,
            });
        }
    }

    files.sort_by(|a, b| {
        (a.kind != AppFileKind::Bundle)
            .cmp(&(b.kind != AppFileKind::Bundle))
            .then_with(|| b.bytes.cmp(&a.bytes))
    });
    AppAnalysis {
        app: app.clone(),
        files,
    }
}

fn build_query(app: &InstalledApp, installed: &[InstalledApp]) -> Query {
    let ids: Vec<String> = app.id.iter().cloned().collect();

    let mut names: Vec<String> = Vec::new();
    let mut push_name = |name: &str| {
        let name = name.trim();
        if name.chars().count() >= 3 && !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            names.push(name.to_owned());
        }
    };
    push_name(&app.name);
    if let Some(stem) = app.path.file_stem() {
        push_name(&stem.to_string_lossy());
    }
    if current_platform() == PlatformKind::MacOs
        && let Some(executable) = macos_executable_name(&app.path)
    {
        push_name(&executable);
    }

    let other_ids = installed
        .iter()
        .filter(|other| other.path != app.path)
        .filter_map(|other| other.id.clone())
        .filter(|other| {
            ids.iter()
                .any(|id| other.len() > id.len() && other.starts_with(&format!("{id}.")))
        })
        .collect();

    Query {
        ids,
        names,
        other_ids,
    }
}

fn macos_executable_name(app_path: &Path) -> Option<String> {
    plist::Value::from_file(app_path.join("Contents/Info.plist"))
        .ok()?
        .into_dictionary()?
        .get("CFBundleExecutable")?
        .as_string()
        .map(str::to_owned)
}

/// 返回 `Some(true)` 表示按 ID 精确匹配，`Some(false)` 表示仅按名称匹配。
fn match_entry(entry: &str, matcher: Matcher, query: &Query) -> Option<bool> {
    let stem = strip_known_suffix(entry);

    if query.other_ids.iter().any(|other| {
        stem == other || stem.starts_with(&format!("{other}.")) || entry.contains(other.as_str())
    }) {
        return None;
    }

    match matcher {
        Matcher::Standard => {
            if query
                .ids
                .iter()
                .any(|id| stem == id || stem.starts_with(&format!("{id}.")))
            {
                return Some(true);
            }
            query
                .names
                .iter()
                .any(|name| stem.eq_ignore_ascii_case(name))
                .then_some(false)
        }
        Matcher::Contains => query
            .ids
            .iter()
            .any(|id| entry.contains(id.as_str()))
            .then_some(true),
        Matcher::DotDir => {
            let hidden = stem.strip_prefix('.')?;
            let hit = query
                .ids
                .iter()
                .chain(query.names.iter())
                .any(|name| hidden.eq_ignore_ascii_case(name));
            hit.then_some(false)
        }
    }
}

fn strip_known_suffix(name: &str) -> &str {
    for suffix in [".plist", ".savedState", ".binarycookies", ".lockfile"] {
        if let Some(stem) = name.strip_suffix(suffix) {
            return stem;
        }
    }
    name
}

fn spots(home: &Path, system_roots: &[PathBuf]) -> Vec<Spot> {
    use AppFileKind as K;
    use Matcher::{Contains, DotDir, Standard};

    let mut spots = Vec::new();
    let mut add = |dir: PathBuf, kind: AppFileKind, matcher: Matcher, system_level: bool| {
        spots.push(Spot {
            dir,
            kind,
            matcher,
            system_level,
        });
    };

    match current_platform() {
        PlatformKind::MacOs => {
            let lib = home.join("Library");
            add(lib.join("Application Support"), K::Support, Standard, false);
            add(lib.join("Caches"), K::Cache, Standard, false);
            add(lib.join("Preferences"), K::Preferences, Standard, false);
            add(lib.join("Preferences/ByHost"), K::Preferences, Standard, false);
            add(lib.join("Logs"), K::Logs, Standard, false);
            add(lib.join("Containers"), K::Container, Standard, false);
            add(lib.join("Group Containers"), K::Container, Contains, false);
            add(lib.join("Application Scripts"), K::Support, Standard, false);
            add(lib.join("Saved Application State"), K::SavedState, Standard, false);
            add(lib.join("HTTPStorages"), K::WebData, Standard, false);
            add(lib.join("WebKit"), K::WebData, Standard, false);
            add(lib.join("Cookies"), K::WebData, Standard, false);
            add(lib.join("LaunchAgents"), K::LaunchItem, Standard, false);
            add(home.join(".config"), K::Config, Standard, false);
            add(home.to_owned(), K::Hidden, DotDir, false);

            for root in system_roots {
                add(root.join("Application Support"), K::Support, Standard, true);
                add(root.join("Caches"), K::Cache, Standard, true);
                add(root.join("Preferences"), K::Preferences, Standard, true);
                add(root.join("LaunchAgents"), K::LaunchItem, Standard, true);
                add(root.join("LaunchDaemons"), K::LaunchItem, Standard, true);
                add(root.join("PrivilegedHelperTools"), K::LaunchItem, Standard, true);
            }
        }
        _ => {
            add(home.join(".config"), K::Config, Standard, false);
            add(home.join(".cache"), K::Cache, Standard, false);
            add(home.join(".local/share"), K::Support, Standard, false);
            add(home.join(".local/state"), K::Logs, Standard, false);
            add(home.join(".var/app"), K::Container, Standard, false);
            add(home.to_owned(), K::Hidden, DotDir, false);
        }
    }
    spots
}

// ───────────────────────────── 运行检测与卸载 ─────────────────────────────

/// 应用是否仍在运行（运行中的应用不应被卸载）。
pub fn is_app_running(app: &InstalledApp) -> bool {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);

    let id = app.id.as_deref().map(str::to_lowercase);
    system.processes().values().any(|process| {
        if current_platform() == PlatformKind::MacOs {
            process.exe().is_some_and(|exe| exe.starts_with(&app.path))
        } else {
            let name = process.name().to_string_lossy().to_lowercase();
            id.as_deref().is_some_and(|id| id == name) || app.name.to_lowercase() == name
        }
    })
}

/// 将勾选的文件移到废纸篓（可恢复）。需要管理员权限的系统级文件失败时会记录在报告里。
pub fn uninstall_files(files: &[AppFile]) -> CleanReport {
    let mut report = CleanReport::default();
    for file in files.iter().filter(|file| file.selected) {
        match clean_path(&file.path, CleanMode::Trash) {
            Ok(()) => {
                report.removed += 1;
                report.bytes = report.bytes.saturating_add(file.bytes);
            }
            Err(error) => {
                report.failed += 1;
                report
                    .errors
                    .push(format!("{}: {error}", file.path.display()));
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0_u8; bytes]).unwrap();
    }

    fn demo_app(dir: &Path, id: &str, name: &str) -> InstalledApp {
        InstalledApp {
            name: name.into(),
            id: Some(id.into()),
            version: None,
            path: dir.join(format!("Applications/{name}.app")),
            bytes: 100,
            removable: true,
            icon: None,
        }
    }

    #[test]
    fn finds_leftovers_and_excludes_sibling_apps() {
        if current_platform() != PlatformKind::MacOs {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let lib = home.join("Library");

        let app = demo_app(home, "com.demo.Notes", "Notes Pro");
        let pro = demo_app(home, "com.demo.Notes.Beta", "Notes Beta");

        make(&lib.join("Caches/com.demo.Notes/a.bin"), 10);
        make(&lib.join("Preferences/com.demo.Notes.plist"), 10);
        make(&lib.join("Application Support/Notes Pro/db"), 10);
        make(&lib.join("Group Containers/ABCDE.com.demo.Notes/x"), 10);
        make(&home.join(".notes pro/rc"), 10);
        // 属于另一个应用，不应被选中
        make(&lib.join("Caches/com.demo.Notes.Beta/b.bin"), 10);
        make(&lib.join("Preferences/com.demo.Notes.Beta.plist"), 10);
        // 无关文件
        make(&lib.join("Caches/com.other.App/c.bin"), 10);

        let analysis = analyze_in(&app, &[app.clone(), pro], home, &[]);
        let names: Vec<String> = analysis
            .files
            .iter()
            .map(|file| {
                file.path
                    .strip_prefix(home)
                    .unwrap_or(&file.path)
                    .display()
                    .to_string()
            })
            .collect();

        assert!(names.iter().any(|n| n.ends_with("Caches/com.demo.Notes")));
        assert!(names.iter().any(|n| n.ends_with("Preferences/com.demo.Notes.plist")));
        assert!(names.iter().any(|n| n.ends_with("Application Support/Notes Pro")));
        assert!(names.iter().any(|n| n.contains("Group Containers/ABCDE.com.demo.Notes")));
        assert!(names.iter().any(|n| n.ends_with(".notes pro")));
        assert!(!names.iter().any(|n| n.contains("Beta")), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("com.other")), "{names:?}");

        let by_name = |needle: &str| analysis.files.iter().find(|f| f.path.ends_with(needle)).unwrap();
        assert!(by_name("Caches/com.demo.Notes").selected);
        assert!(!by_name("Application Support/Notes Pro").selected, "名称匹配默认不勾选");
        assert!(!by_name(".notes pro").selected);
        assert_eq!(analysis.files[0].kind, AppFileKind::Bundle);
    }

    #[test]
    fn match_entry_rules() {
        let query = Query {
            ids: vec!["com.demo.Notes".into()],
            names: vec!["Notes Pro".into()],
            other_ids: vec![],
        };
        assert_eq!(match_entry("com.demo.Notes.plist", Matcher::Standard, &query), Some(true));
        assert_eq!(match_entry("com.demo.Notes.ShipIt", Matcher::Standard, &query), Some(true));
        assert_eq!(match_entry("notes pro", Matcher::Standard, &query), Some(false));
        assert_eq!(match_entry("com.demo.NotesX", Matcher::Standard, &query), None);
        assert_eq!(match_entry("com.demo.Notes", Matcher::DotDir, &query), None);
    }
}
