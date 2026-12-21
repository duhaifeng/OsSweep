//! 应用卸载：列出已安装应用，并分析其散落在系统各处的残留数据。
//!
//! 匹配策略（偏保守，避免误删别的应用的数据）：
//! - 按 Bundle ID 精确匹配的文件默认勾选；
//! - 仅按应用名称匹配的文件、系统级文件默认不勾选，由用户自行确认；
//! - 如果某个文件更像是另一个已安装应用的数据（例如 `com.x.App.Pro` 与 `com.x.App`），直接排除。

use crate::clean::{CleanMode, CleanReport, clean_path};
use crate::platform::{PlatformKind, current_platform};
use crate::scan::path_size;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;
use sysinfo::{ProcessesToUpdate, System};

#[derive(Debug, Clone)]
pub struct InstalledApp {
    pub name: String,
    /// macOS 的 Bundle ID，或 Linux 上 .desktop 文件名（不含扩展名）。
    pub id: Option<String>,
    pub version: Option<String>,
    /// macOS 上是 `.app` 目录，Linux 上是 `.desktop` 文件。
    pub path: PathBuf,
    /// 应用本体的磁盘占用。
    pub bytes: u64,
    /// 本体 + 全部残留数据的合计占用（与 CleanMyMac 等工具的口径一致）。
    pub total_bytes: u64,
    /// 应用本体的路径能否直接删除。Linux 上由包管理器安装的应用为 false，改走 `package`。
    pub removable: bool,
    /// Linux 上由 apt、flatpak 或 snap 安装时的卸载信息。
    pub package: Option<InstalledPackage>,
    /// macOS 上是 `.icns` 文件；Linux 上是 `.desktop` 里的 `Icon=`（绝对路径或图标名）。
    pub icon: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageSource {
    Apt,
    Flatpak { user: bool },
    Snap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPackage {
    pub source: PackageSource,
    pub name: String,
}

impl InstalledPackage {
    pub fn command_label(&self) -> String {
        match self.source {
            PackageSource::Apt => format!("apt remove {}", self.name),
            PackageSource::Snap => format!("snap remove {}", self.name),
            PackageSource::Flatpak { user: false } => format!("flatpak uninstall {}", self.name),
            PackageSource::Flatpak { user: true } => {
                format!("flatpak uninstall --user {}", self.name)
            }
        }
    }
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
    fill_totals(&mut apps);
    apps.sort_by(|a, b| {
        b.total_bytes
            .cmp(&a.total_bytes)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    apps
}

/// 为每个应用计算"本体 + 残留"的合计，多线程并行。
fn fill_totals(apps: &mut [InstalledApp]) {
    if apps.is_empty() {
        return;
    }
    let snapshot = apps.to_vec();
    let threads = thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8);
    let chunk = apps.len().div_ceil(threads).max(1);
    thread::scope(|scope| {
        for part in apps.chunks_mut(chunk) {
            let snapshot = &snapshot;
            scope.spawn(move || {
                for app in part {
                    app.total_bytes = analyze_app(app, snapshot).total_bytes();
                }
            });
        }
    });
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

    let name = localized_app_name(path, string("CFBundleDevelopmentRegion").as_deref())
        .or_else(|| string("CFBundleDisplayName"))
        .unwrap_or(stem);

    Some(InstalledApp {
        name,
        id,
        version: string("CFBundleShortVersionString").or_else(|| string("CFBundleVersion")),
        path: path.to_owned(),
        bytes: 0,
        total_bytes: 0,
        removable: true,
        package: None,
        icon: macos_icon_path(path, info.as_ref()),
    })
}

/// 系统偏好语言（`defaults read -g AppleLanguages`），如 `["en-CN", "zh-Hans-CN"]`。
fn preferred_languages() -> &'static [String] {
    static LANGUAGES: OnceLock<Vec<String>> = OnceLock::new();
    LANGUAGES.get_or_init(|| {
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
    })
}

/// `zh-Hans-CN` → `zh-Hans-CN`、`zh_Hans_CN`、`zh-Hans`、`zh_CN`、`zh`……
fn lproj_candidates(language: &str) -> Vec<String> {
    let parts: Vec<&str> = language.split('-').collect();
    let mut out = vec![language.to_owned(), language.replace('-', "_")];
    if parts.len() > 2 {
        out.push(parts[..2].join("-"));
        out.push(parts[..2].join("_"));
    }
    match parts.get(1).copied() {
        Some("Hans") => out.push("zh_CN".into()),
        Some("Hant") => out.extend(["zh_TW".into(), "zh_HK".into()]),
        _ => {}
    }
    out.push(parts[0].to_owned());
    out
}

fn language_base(tag: &str) -> String {
    let base = tag.split(['-', '_']).next().unwrap_or(tag).to_lowercase();
    if base == "english" { "en".into() } else { base }
}

/// 应用在系统语言下的显示名（例如目录名 `ME.app`，但显示为"京ME"）。
///
/// 与系统一致：按偏好语言顺序，取应用第一个有本地化目录的语言；
/// 若先遇到的是应用的开发语言，则使用 `Info.plist` 里的名字（返回 `None`）。
fn localized_app_name(app: &Path, development_region: Option<&str>) -> Option<String> {
    let resources = app.join("Contents/Resources");
    let development = language_base(development_region.unwrap_or("en"));

    for language in preferred_languages() {
        let existing = lproj_candidates(language)
            .into_iter()
            .map(|name| resources.join(format!("{name}.lproj")))
            .find(|dir| dir.is_dir());
        if let Some(dir) = existing {
            let file = dir.join("InfoPlist.strings");
            return read_strings_value(&file, "CFBundleDisplayName")
                .or_else(|| read_strings_value(&file, "CFBundleName"));
        }
        if language_base(language) == development {
            return None;
        }
    }
    None
}

/// 读取 `InfoPlist.strings` 里的某个键；支持 plist（XML/二进制）和老式文本格式。
fn read_strings_value(file: &Path, key: &str) -> Option<String> {
    let bytes = fs::read(file).ok()?;
    if let Ok(value) = plist::Value::from_reader(std::io::Cursor::new(&bytes))
        && let Some(found) = value
            .as_dictionary()
            .and_then(|dict| dict.get(key))
            .and_then(plist::Value::as_string)
    {
        return Some(found.trim().to_owned()).filter(|v| !v.is_empty());
    }

    let text = if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let little = bytes[0] == 0xFF;
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    text.lines().find_map(|line| {
        let (left, right) = line.split_once('=')?;
        (left.trim().trim_matches('"') == key)
            .then(|| {
                right
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .trim_matches('"')
                    .to_owned()
            })
            .filter(|value| !value.is_empty())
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
        .find(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("icns"))
        })
}

fn list_desktop_apps() -> Vec<InstalledApp> {
    let home = std::env::home_dir();
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/snapd/desktop/applications"),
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
    attach_apt_packages(&mut apps);
    apps
}

fn read_desktop_entry(path: &Path, home: Option<&Path>) -> Option<InstalledApp> {
    let text = fs::read_to_string(path).ok()?;
    let mut name = None;
    let mut icon = None;
    let mut snap = None;
    let mut flatpak = None;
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
            icon = Some(value.trim())
                .filter(|v| !v.is_empty())
                .map(PathBuf::from);
        } else if let Some(value) = line.strip_prefix("X-SnapInstanceName=") {
            snap = Some(value.trim().to_owned()).filter(|value| !value.is_empty());
        } else if let Some(value) = line.strip_prefix("X-Flatpak=") {
            flatpak = Some(value.trim().to_owned()).filter(|value| !value.is_empty());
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
    let package = if let Some(name) = snap.filter(|name| valid_package_name(name)) {
        Some(InstalledPackage {
            source: PackageSource::Snap,
            name,
        })
    } else if is_flatpak_export(path) {
        let name = flatpak
            .filter(|name| valid_package_name(name))
            .or_else(|| valid_package_name(&id).then(|| id.clone()));
        name.map(|name| InstalledPackage {
            source: PackageSource::Flatpak {
                user: home.is_some_and(|home| path.starts_with(home)),
            },
            name,
        })
    } else {
        None
    };
    Some(InstalledApp {
        name: name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.clone()),
        id: Some(id),
        version: None,
        path: path.to_owned(),
        bytes: 0,
        total_bytes: 0,
        removable: package.is_none() && home.is_some_and(|home| path.starts_with(home)),
        package,
        icon,
    })
}

fn is_flatpak_export(path: &Path) -> bool {
    path.to_string_lossy()
        .contains("/flatpak/exports/share/applications/")
}

fn valid_package_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '+' | '-' | '_'))
}

/// 给还没有包信息、且由 dpkg 登记的应用补上 apt 包名。Essential / required 包不自动卸载。
fn attach_apt_packages(apps: &mut [InstalledApp]) {
    let paths: Vec<PathBuf> = apps
        .iter()
        .filter(|app| app.package.is_none())
        .map(|app| app.path.clone())
        .filter(|path| path.starts_with("/usr") || path.starts_with("/opt"))
        .collect();
    if paths.is_empty() {
        return;
    }
    let owners = apt_owners(&paths);
    let mut names: Vec<String> = owners.values().cloned().collect();
    names.sort();
    names.dedup();
    let protected = protected_apt_packages(&names);
    for app in apps.iter_mut() {
        let Some(name) = owners.get(&app.path) else {
            continue;
        };
        if protected.contains(name) {
            continue;
        }
        app.package = Some(InstalledPackage {
            source: PackageSource::Apt,
            name: name.clone(),
        });
    }
}

fn apt_owners(paths: &[PathBuf]) -> HashMap<PathBuf, String> {
    let mut owners = HashMap::new();
    for chunk in paths.chunks(200) {
        let mut command = std::process::Command::new("dpkg-query");
        command.arg("-S");
        command.args(chunk);
        let Ok(output) = command.output() else {
            continue;
        };
        owners.extend(parse_dpkg_search(&String::from_utf8_lossy(&output.stdout)));
    }
    owners
}

fn parse_dpkg_search(stdout: &str) -> HashMap<PathBuf, String> {
    let mut owners = HashMap::new();
    for line in stdout.lines() {
        let Some((package, path)) = line.split_once(": ") else {
            continue;
        };
        let package = package.trim();
        let path = PathBuf::from(path.trim());
        if package.contains([',', ' ']) || !path.is_absolute() || !valid_package_name(package) {
            continue;
        }
        owners.insert(path, package.to_owned());
    }
    owners
}

fn protected_apt_packages(names: &[String]) -> HashSet<String> {
    if names.is_empty() {
        return HashSet::new();
    }
    let mut command = std::process::Command::new("dpkg-query");
    command.args(["-W", "-f", "${Package}\t${Essential}\t${Priority}\n"]);
    command.args(names);
    let Ok(output) = command.output() else {
        return HashSet::new();
    };
    parse_protected_packages(&String::from_utf8_lossy(&output.stdout))
}

fn parse_protected_packages(stdout: &str) -> HashSet<String> {
    let mut protected = HashSet::new();
    for line in stdout.lines() {
        let mut parts = line.split('\t');
        let Some(name) = parts.next().map(str::trim).filter(|name| !name.is_empty()) else {
            continue;
        };
        let essential = parts.next().unwrap_or("").trim();
        let priority = parts.next().unwrap_or("").trim();
        if essential.eq_ignore_ascii_case("yes") || priority == "required" {
            protected.insert(name.to_owned());
        }
    }
    protected
}

fn remove_command(package: &InstalledPackage) -> Result<std::process::Command, String> {
    if !valid_package_name(&package.name) {
        return Err("invalid package name".into());
    }
    let mut command = match package.source {
        PackageSource::Apt => {
            let mut command = std::process::Command::new("pkexec");
            command.args(["apt-get", "remove", "-y", "--", &package.name]);
            command
        }
        PackageSource::Snap => {
            let mut command = std::process::Command::new("pkexec");
            command.args(["snap", "remove", &package.name]);
            command
        }
        PackageSource::Flatpak { user } => {
            let mut command = std::process::Command::new("flatpak");
            command.args(["uninstall", "-y"]);
            command.arg(if user { "--user" } else { "--system" });
            command.arg(&package.name);
            command
        }
    };
    command.stdin(std::process::Stdio::null());
    Ok(command)
}

fn remove_package(package: &InstalledPackage) -> Result<(), String> {
    let output = remove_command(package)?
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let message = stderr
        .lines()
        .chain(stdout.lines())
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("package remove failed");
    Err(message.trim().to_owned())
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
    /// 厂商名（`com.google.Chrome` → `google`、`Google Chrome` → `Google`）。
    vendors: Vec<String>,
    /// 厂商目录下的产品名（`Google/Chrome` 里的 `Chrome`）。
    products: Vec<String>,
}

#[derive(Clone, Copy)]
enum Matcher {
    /// 条目名与 ID / 名称匹配（Application Support、Caches 等）。
    Standard,
    /// 条目名中包含 Bundle ID（Group Containers 形如 `TEAMID.com.x.App`）。
    Contains,
    /// `~/.name` 形式的隐藏目录。
    DotDir,
    /// `<目录>/<厂商>/<产品>` 两级结构（如 `Application Support/Google/Chrome`）。
    Vendor,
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
        if matches!(spot.matcher, Matcher::Vendor) {
            for path in vendor_children(&spot.dir, &query) {
                if !seen.insert(path.clone()) {
                    continue;
                }
                files.push(AppFile {
                    kind: spot.kind,
                    bytes: path_size(&path).unwrap_or(0),
                    path,
                    selected: false,
                    exact: false,
                    system_level: spot.system_level,
                });
            }
            continue;
        }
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

    let (vendors, products) = vendors_and_products(&ids, &names);
    Query {
        ids,
        names,
        other_ids,
        vendors,
        products,
    }
}

fn vendors_and_products(ids: &[String], names: &[String]) -> (Vec<String>, Vec<String>) {
    fn push_unique(list: &mut Vec<String>, value: &str) {
        let value = value.trim();
        if value.chars().count() >= 3 && !list.iter().any(|v| v.eq_ignore_ascii_case(value)) {
            list.push(value.to_owned());
        }
    }

    let mut vendors = Vec::new();
    let mut products = Vec::new();

    for id in ids {
        let segments: Vec<&str> = id.split('.').collect();
        // com.google.Chrome → google / Chrome；abnerworks.Typora → abnerworks / Typora
        let vendor_index = if segments.len() >= 3 { 1 } else { 0 };
        if segments.len() >= 2 {
            push_unique(&mut vendors, segments[vendor_index]);
            if let Some(last) = segments.last() {
                push_unique(&mut products, last);
            }
        }
    }
    for name in names {
        push_unique(&mut products, name);
        // "Google Chrome" → 厂商 Google，产品 Chrome
        if let Some((first, rest)) = name.split_once(' ') {
            push_unique(&mut vendors, first);
            push_unique(&mut products, rest);
        }
    }
    (vendors, products)
}

/// 在 `<dir>/<厂商>/<产品>` 里找属于该应用的目录。
fn vendor_children(dir: &Path, query: &Query) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !query.vendors.iter().any(|v| v.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let Ok(children) = fs::read_dir(entry.path()) else {
            continue;
        };
        for child in children.flatten() {
            let child_name = child.file_name().to_string_lossy().into_owned();
            let stem = strip_known_suffix(&child_name);
            let is_other_app = query
                .other_ids
                .iter()
                .any(|other| stem == other || stem.starts_with(&format!("{other}.")));
            if !is_other_app
                && query
                    .products
                    .iter()
                    .any(|product| stem.eq_ignore_ascii_case(product))
            {
                found.push(child.path());
            }
        }
    }
    found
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
        Matcher::Vendor => None,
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
    use Matcher::{Contains, DotDir, Standard, Vendor};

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
            add(lib.join("Application Support"), K::Support, Vendor, false);
            add(lib.join("Caches"), K::Cache, Standard, false);
            add(lib.join("Caches"), K::Cache, Vendor, false);
            add(lib.join("Logs"), K::Logs, Vendor, false);
            add(lib.join("Preferences"), K::Preferences, Standard, false);
            add(
                lib.join("Preferences/ByHost"),
                K::Preferences,
                Standard,
                false,
            );
            add(lib.join("Logs"), K::Logs, Standard, false);
            add(lib.join("Containers"), K::Container, Standard, false);
            add(lib.join("Group Containers"), K::Container, Contains, false);
            add(lib.join("Application Scripts"), K::Support, Standard, false);
            add(
                lib.join("Saved Application State"),
                K::SavedState,
                Standard,
                false,
            );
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
                add(
                    root.join("PrivilegedHelperTools"),
                    K::LaunchItem,
                    Standard,
                    true,
                );
            }
        }
        _ => {
            add(home.join(".config"), K::Config, Standard, false);
            add(home.join(".config"), K::Config, Vendor, false);
            add(home.join(".cache"), K::Cache, Standard, false);
            add(home.join(".cache"), K::Cache, Vendor, false);
            add(home.join(".local/share"), K::Support, Standard, false);
            add(home.join(".local/share"), K::Support, Vendor, false);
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

/// 先用包管理器卸载软件本身，再把勾选的用户数据移到废纸篓。
/// 包管理器失败或用户取消授权时，不再继续删数据。
pub fn uninstall_app(app: &InstalledApp, files: &[AppFile]) -> CleanReport {
    let mut report = CleanReport::default();
    if let Some(package) = &app.package
        && let Err(error) = remove_package(package)
    {
        report.failed += 1;
        report
            .errors
            .push(format!("{}: {error}", package.command_label()));
        return report;
    }
    if app.package.is_some() {
        report.removed += 1;
    }
    let files = uninstall_files(files);
    report.removed += files.removed;
    report.failed += files.failed;
    report.bytes = report.bytes.saturating_add(files.bytes);
    report.errors.extend(files.errors);
    report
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
            total_bytes: 0,
            removable: true,
            package: None,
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
        assert!(
            names
                .iter()
                .any(|n| n.ends_with("Preferences/com.demo.Notes.plist"))
        );
        assert!(
            names
                .iter()
                .any(|n| n.ends_with("Application Support/Notes Pro"))
        );
        assert!(
            names
                .iter()
                .any(|n| n.contains("Group Containers/ABCDE.com.demo.Notes"))
        );
        assert!(names.iter().any(|n| n.ends_with(".notes pro")));
        assert!(!names.iter().any(|n| n.contains("Beta")), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("com.other")), "{names:?}");

        let by_name = |needle: &str| {
            analysis
                .files
                .iter()
                .find(|f| f.path.ends_with(needle))
                .unwrap()
        };
        assert!(by_name("Caches/com.demo.Notes").selected);
        assert!(
            !by_name("Application Support/Notes Pro").selected,
            "名称匹配默认不勾选"
        );
        assert!(!by_name(".notes pro").selected);
        assert_eq!(analysis.files[0].kind, AppFileKind::Bundle);
    }

    #[test]
    fn finds_vendor_product_directories() {
        if current_platform() != PlatformKind::MacOs {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let lib = home.join("Library");

        let chrome = demo_app(home, "com.demo.Browser", "Demo Browser");
        let canary = demo_app(home, "com.demo.Browser.canary", "Demo Browser Canary");

        make(&lib.join("Application Support/Demo/Browser/Default/db"), 10);
        make(&lib.join("Caches/Demo/Browser/cache.bin"), 10);
        make(&lib.join("Application Support/Demo/Browser Canary/db"), 10);
        make(&lib.join("Application Support/Demo/Other/db"), 10);

        let analysis = analyze_in(&chrome, &[chrome.clone(), canary], home, &[]);
        let paths: Vec<String> = analysis
            .files
            .iter()
            .map(|f| f.path.strip_prefix(home).unwrap().display().to_string())
            .collect();
        assert!(
            paths.contains(&"Library/Application Support/Demo/Browser".to_owned()),
            "{paths:?}"
        );
        assert!(
            paths.contains(&"Library/Caches/Demo/Browser".to_owned()),
            "{paths:?}"
        );
        assert!(
            !paths
                .iter()
                .any(|p| p.contains("Canary") || p.contains("Other")),
            "{paths:?}"
        );
        assert!(
            analysis
                .files
                .iter()
                .filter(|f| f.kind != AppFileKind::Bundle)
                .all(|f| !f.selected)
        );
    }

    #[test]
    fn reads_localized_strings_in_text_format() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("InfoPlist.strings");
        fs::write(
            &file,
            "\"CFBundleDisplayName\" = \"京ME\";\n\"CFBundleName\" = \"ME\";\n",
        )
        .unwrap();
        assert_eq!(
            read_strings_value(&file, "CFBundleDisplayName").as_deref(),
            Some("京ME")
        );
        assert_eq!(read_strings_value(&file, "Missing"), None);
    }

    #[test]
    fn match_entry_rules() {
        let query = Query {
            ids: vec!["com.demo.Notes".into()],
            names: vec!["Notes Pro".into()],
            other_ids: vec![],
            vendors: vec![],
            products: vec![],
        };
        assert_eq!(
            match_entry("com.demo.Notes.plist", Matcher::Standard, &query),
            Some(true)
        );
        assert_eq!(
            match_entry("com.demo.Notes.ShipIt", Matcher::Standard, &query),
            Some(true)
        );
        assert_eq!(
            match_entry("notes pro", Matcher::Standard, &query),
            Some(false)
        );
        assert_eq!(
            match_entry("com.demo.NotesX", Matcher::Standard, &query),
            None
        );
        assert_eq!(match_entry("com.demo.Notes", Matcher::DotDir, &query), None);
    }

    #[test]
    fn parses_dpkg_search_and_skips_ambiguous_owners() {
        let owners = parse_dpkg_search(
            "gnome-calculator: /usr/share/applications/org.gnome.Calculator.desktop\n\
             foo, bar: /usr/share/applications/shared.desktop\n\
             not a package: /tmp/x.desktop\n",
        );
        assert_eq!(
            owners
                .get(Path::new(
                    "/usr/share/applications/org.gnome.Calculator.desktop"
                ))
                .map(String::as_str),
            Some("gnome-calculator")
        );
        assert!(!owners.contains_key(Path::new("/usr/share/applications/shared.desktop")));
    }

    #[test]
    fn required_packages_are_protected() {
        let protected = parse_protected_packages("bash\tyes\trequired\nhtop\tno\toptional\n");
        assert!(protected.contains("bash"));
        assert!(!protected.contains("htop"));
    }

    #[test]
    fn package_remove_commands_use_the_package_manager() {
        let apt = InstalledPackage {
            source: PackageSource::Apt,
            name: "gnome-calculator".into(),
        };
        let command = remove_command(&apt).unwrap();
        assert_eq!(command.get_program(), "pkexec");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["apt-get", "remove", "-y", "--", "gnome-calculator"]
        );

        let snap = InstalledPackage {
            source: PackageSource::Snap,
            name: "firefox".into(),
        };
        let command = remove_command(&snap).unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["snap", "remove", "firefox"]
        );

        let flatpak = InstalledPackage {
            source: PackageSource::Flatpak { user: true },
            name: "com.example.App".into(),
        };
        let command = remove_command(&flatpak).unwrap();
        assert_eq!(command.get_program(), "flatpak");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["uninstall", "-y", "--user", "com.example.App"]
        );
        assert!(
            remove_command(&InstalledPackage {
                source: PackageSource::Apt,
                name: "bad name".into(),
            })
            .is_err()
        );
    }

    #[test]
    fn reads_snap_and_flatpak_desktop_packages() {
        let tmp = tempfile::tempdir().unwrap();
        let snap = tmp.path().join("firefox_firefox.desktop");
        fs::write(
            &snap,
            "[Desktop Entry]\nType=Application\nName=Firefox\nX-SnapInstanceName=firefox\n",
        )
        .unwrap();
        let app = read_desktop_entry(&snap, None).unwrap();
        assert_eq!(
            app.package,
            Some(InstalledPackage {
                source: PackageSource::Snap,
                name: "firefox".into(),
            })
        );
        assert!(!app.removable);

        let flatpak_dir = tmp.path().join("flatpak/exports/share/applications");
        fs::create_dir_all(&flatpak_dir).unwrap();
        let flatpak = flatpak_dir.join("com.example.App.desktop");
        fs::write(
            &flatpak,
            "[Desktop Entry]\nType=Application\nName=Example\nX-Flatpak=com.example.App\n",
        )
        .unwrap();
        let app = read_desktop_entry(&flatpak, Some(tmp.path())).unwrap();
        assert_eq!(
            app.package,
            Some(InstalledPackage {
                source: PackageSource::Flatpak { user: true },
                name: "com.example.App".into(),
            })
        );
    }

    #[test]
    fn attaches_apt_package_for_installed_desktop_file() {
        let path = PathBuf::from("/usr/share/applications/org.gnome.Calculator.desktop");
        if !path.is_file() {
            return;
        }
        let mut apps = vec![demo_app(
            &PathBuf::from("/"),
            "org.gnome.Calculator",
            "Calculator",
        )];
        apps[0].path = path;
        apps[0].removable = false;
        attach_apt_packages(&mut apps);
        assert_eq!(
            apps[0]
                .package
                .as_ref()
                .map(|package| package.command_label()),
            Some("apt remove gnome-calculator".to_owned())
        );
    }
}
