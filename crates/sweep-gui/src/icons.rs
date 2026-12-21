//! 应用图标解码：macOS 读 `.icns`，Linux 按当前图标主题（含继承、SVG）查找。

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use sweep_core::InstalledApp;

const ICON_SIZE: u32 = 64;

#[derive(Default)]
pub struct IconCache {
    textures: HashMap<PathBuf, Option<egui::TextureHandle>>,
}

impl IconCache {
    /// 返回应用图标纹理；首次请求时解码，失败会记住，不会重复尝试。
    pub fn get(&mut self, ctx: &egui::Context, app: &InstalledApp) -> Option<egui::TextureHandle> {
        let key = app.icon.clone()?;
        if let Some(cached) = self.textures.get(&key) {
            return cached.clone();
        }
        let texture = resolve_icon_file(&key)
            .and_then(|file| decode(&file))
            .map(|image| {
                ctx.load_texture(
                    format!("app-icon:{}", key.display()),
                    image,
                    egui::TextureOptions::LINEAR,
                )
            });
        self.textures.insert(key, texture.clone());
        texture
    }
}

/// macOS 上 `icon` 已是 `.icns` 路径；Linux 上可能是绝对路径或图标主题里的名字。
fn resolve_icon_file(icon: &Path) -> Option<PathBuf> {
    if icon.is_absolute() {
        return icon.is_file().then(|| icon.to_owned());
    }
    let name = icon.to_str()?;
    system_index().lookup(name)
}

fn system_index() -> &'static IconIndex {
    static INDEX: OnceLock<IconIndex> = OnceLock::new();
    INDEX.get_or_init(IconIndex::from_session)
}

/// 同一主题里的图标目录，已按更适合界面展示的顺序排好。
struct IconDir {
    path: PathBuf,
    rank: u32,
}

struct IconIndex {
    themes: Vec<Vec<IconDir>>,
    pixmaps: Vec<PathBuf>,
}

impl IconIndex {
    fn from_session() -> Self {
        Self::from_roots(&session_icon_theme(), &icon_bases(), &pixmap_dirs())
    }

    fn from_roots(theme: &str, bases: &[PathBuf], pixmaps: &[PathBuf]) -> Self {
        let themes = theme_chain(bases, theme)
            .into_iter()
            .map(|name| collect_dirs(bases, &name))
            .filter(|dirs| !dirs.is_empty())
            .collect();
        Self {
            themes,
            pixmaps: pixmaps.to_vec(),
        }
    }

    fn lookup(&self, icon: &str) -> Option<PathBuf> {
        let name = icon_stem(icon);
        for theme in &self.themes {
            if let Some(path) = find_named(theme, name, false) {
                return Some(path);
            }
        }
        if let Some(path) = find_in_flat(&self.pixmaps, name) {
            return Some(path);
        }
        // 只有单色符号图标时再用它，避免盖过彩色图标。
        for theme in &self.themes {
            if let Some(path) = find_named(theme, name, true) {
                return Some(path);
            }
        }
        None
    }
}

const ICON_EXTS: &[&str] = &["png", "jpg", "jpeg", "svg", "svgz"];

fn find_named(dirs: &[IconDir], name: &str, symbolic: bool) -> Option<PathBuf> {
    for dir in dirs {
        if symbolic {
            let path = dir.path.join(format!("{name}-symbolic.svg"));
            if path.is_file() {
                return Some(path);
            }
            continue;
        }
        for ext in ICON_EXTS {
            let path = dir.path.join(format!("{name}.{ext}"));
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn find_in_flat(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    for dir in dirs {
        for ext in ICON_EXTS {
            let path = dir.join(format!("{name}.{ext}"));
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn icon_stem(icon: &str) -> &str {
    let base = icon.rsplit(['/', '\\']).next().unwrap_or(icon);
    let lower = base.to_ascii_lowercase();
    for ext in [".png", ".jpg", ".jpeg", ".svg", ".svgz", ".xpm"] {
        if lower.ends_with(ext) {
            return &base[..base.len() - ext.len()];
        }
    }
    base
}

/// 当前主题在前，接着是 `index.theme` 里的 `Inherits`，最后兜底 `hicolor`。
fn theme_chain(bases: &[PathBuf], theme: &str) -> Vec<String> {
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = VecDeque::from([theme.to_owned()]);
    while let Some(name) = pending.pop_front() {
        if name.is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        for parent in inherits_of(bases, &name) {
            if !seen.contains(&parent) {
                pending.push_back(parent);
            }
        }
        chain.push(name);
    }
    if seen.insert("hicolor".into()) {
        chain.push("hicolor".into());
    }
    chain
}

fn inherits_of(bases: &[PathBuf], theme: &str) -> Vec<String> {
    for base in bases {
        let Ok(text) = std::fs::read_to_string(base.join(theme).join("index.theme")) else {
            continue;
        };
        let mut in_section = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                if in_section {
                    break;
                }
                in_section = line == "[Icon Theme]";
                continue;
            }
            if in_section && let Some(value) = line.strip_prefix("Inherits=") {
                return value
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
        }
        return Vec::new();
    }
    Vec::new()
}

struct SizeInfo {
    scalable: bool,
    pixels: u32,
    symbolic: bool,
}

fn parse_size_dir(name: &str) -> Option<SizeInfo> {
    if name == "symbolic" || name.starts_with("symbolic@") {
        return Some(SizeInfo {
            scalable: true,
            pixels: 0,
            symbolic: true,
        });
    }
    if name == "scalable" || name.starts_with("scalable-") || name.starts_with("scalable@") {
        return Some(SizeInfo {
            scalable: true,
            pixels: 0,
            symbolic: false,
        });
    }
    let (base, scale) = match name.split_once('@') {
        Some((base, rest)) => {
            let scale = rest.trim_end_matches('x').parse::<u32>().ok()?.max(1);
            (base, scale)
        }
        None => (name, 1),
    };
    let (width, height) = base.split_once('x')?;
    let width = width.parse::<u32>().ok()?;
    let height = height.parse::<u32>().ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    Some(SizeInfo {
        scalable: false,
        pixels: width.max(height).saturating_mul(scale),
        symbolic: false,
    })
}

/// 应用图标优先；尺寸靠近 64px 优先。`32x32@2x` 按实际像素算，是 64px。
fn dir_rank(size: &SizeInfo, context: &str) -> Option<u32> {
    let context = match context {
        "apps" => 0,
        "categories" => 1,
        "devices" => 2,
        "places" => 3,
        "mimetypes" => 4,
        "legacy" => 5,
        "status" => 6,
        "emblems" => 7,
        _ => return None,
    };
    let size_rank = if size.scalable {
        40
    } else if size.pixels >= ICON_SIZE {
        ((size.pixels - ICON_SIZE) / 2).min(200)
    } else {
        (ICON_SIZE - size.pixels) * 2
    };
    let symbolic = if size.symbolic { 10_000 } else { 0 };
    Some(symbolic + context * 1_000 + size_rank)
}

fn collect_dirs(bases: &[PathBuf], theme: &str) -> Vec<IconDir> {
    let mut dirs = Vec::new();
    for base in bases {
        let Ok(sizes) = std::fs::read_dir(base.join(theme)) else {
            continue;
        };
        for size_entry in sizes.flatten() {
            let size_name = size_entry.file_name();
            let Some(size_name) = size_name.to_str() else {
                continue;
            };
            let Some(size) = parse_size_dir(size_name) else {
                continue;
            };
            let Ok(contexts) = std::fs::read_dir(size_entry.path()) else {
                continue;
            };
            for context_entry in contexts.flatten() {
                let Ok(file_type) = context_entry.file_type() else {
                    continue;
                };
                if !file_type.is_dir() {
                    continue;
                }
                let context_name = context_entry.file_name();
                let Some(context_name) = context_name.to_str() else {
                    continue;
                };
                let Some(rank) = dir_rank(&size, context_name) else {
                    continue;
                };
                dirs.push(IconDir {
                    path: context_entry.path(),
                    rank,
                });
            }
        }
    }
    dirs.sort_by_key(|dir| dir.rank);
    dirs
}

fn session_icon_theme() -> String {
    if let Some(name) = gsettings_icon_theme() {
        return name;
    }
    for path in gtk_settings_paths() {
        if let Some(name) = gtk_icon_theme_from_file(&path) {
            return name;
        }
    }
    "hicolor".into()
}

fn gsettings_icon_theme() -> Option<String> {
    let output = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "icon-theme"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    normalize_theme_name(&String::from_utf8_lossy(&output.stdout))
}

fn gtk_settings_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(home) = std::env::home_dir() {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        paths.push(config.join("gtk-4.0/settings.ini"));
        paths.push(config.join("gtk-3.0/settings.ini"));
    }
    paths.push(PathBuf::from("/etc/gtk-4.0/settings.ini"));
    paths.push(PathBuf::from("/etc/gtk-3.0/settings.ini"));
    paths
}

fn gtk_icon_theme_from_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let line = line.trim();
        let rest = line.strip_prefix("gtk-icon-theme-name")?;
        let rest = rest.trim_start().strip_prefix('=')?.trim();
        if let Some(name) = normalize_theme_name(rest) {
            return Some(name);
        }
    }
    None
}

fn normalize_theme_name(raw: &str) -> Option<String> {
    let name = raw.trim().trim_matches(|ch| ch == '\'' || ch == '"');
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

fn icon_bases() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Some(home) = std::env::home_dir() {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        push_unique(&mut bases, data_home.join("icons"));
        push_unique(&mut bases, home.join(".icons"));
        push_unique(
            &mut bases,
            home.join(".local/share/flatpak/exports/share/icons"),
        );
    }
    let data_dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for dir in data_dirs.split(':').filter(|dir| !dir.is_empty()) {
        push_unique(&mut bases, PathBuf::from(dir).join("icons"));
    }
    push_unique(
        &mut bases,
        PathBuf::from("/var/lib/flatpak/exports/share/icons"),
    );
    bases
}

fn pixmap_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::home_dir() {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        push_unique(&mut dirs, data_home.join("pixmaps"));
    }
    let data_dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for dir in data_dirs.split(':').filter(|dir| !dir.is_empty()) {
        push_unique(&mut dirs, PathBuf::from(dir).join("pixmaps"));
    }
    dirs
}

fn push_unique(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.iter().any(|item| item == &path) {
        list.push(path);
    }
}

fn decode(path: &Path) -> Option<egui::ColorImage> {
    let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("svgz") {
        return decode_svg(path);
    }
    let rgba = if ext.eq_ignore_ascii_case("icns") {
        decode_icns(path)?
    } else {
        image::open(path).ok()?.into_rgba8()
    };
    let resized = if rgba.width() > ICON_SIZE || rgba.height() > ICON_SIZE {
        image::imageops::resize(
            &rgba,
            ICON_SIZE,
            ICON_SIZE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        rgba
    };
    let size = [resized.width() as usize, resized.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        resized.as_raw(),
    ))
}

/// SVG 直接画到目标尺寸。tiny-skia 给出的是预乘 alpha。
fn decode_svg(path: &Path) -> Option<egui::ColorImage> {
    let data = std::fs::read(path).ok()?;
    let options = resvg::usvg::Options {
        resources_dir: path.parent().map(Path::to_owned),
        ..resvg::usvg::Options::default()
    };
    let tree =
        resvg::usvg::Tree::from_data(&data, &options, &resvg::usvg::Resolvers::default()).ok()?;
    let size = tree.size();
    let scale = (ICON_SIZE as f32) / size.width().max(size.height());
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(egui::ColorImage::from_rgba_premultiplied(
        [width as usize, height as usize],
        pixmap.data(),
    ))
}

/// 选一个不小于目标尺寸、最接近的图标；都比目标小就取最大的。
fn decode_icns(path: &Path) -> Option<image::RgbaImage> {
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let family = icns::IconFamily::read(file).ok()?;
    let mut types: Vec<icns::IconType> = family
        .available_icons()
        .into_iter()
        .filter(|kind| !kind.is_mask())
        .collect();
    types.sort_by_key(|kind| {
        let width = kind.pixel_width();
        if width >= ICON_SIZE {
            width
        } else {
            u32::MAX - width
        }
    });
    types.into_iter().find_map(|kind| {
        let icon = family.get_icon_with_type(kind).ok()?;
        let icon = icon.convert_to(icns::PixelFormat::RGBA);
        image::RgbaImage::from_raw(icon.width(), icon.height(), icon.data().to_vec())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ubuntu 系统应用（计算器）的图标在 Yaru 主题里，不在 hicolor 的固定尺寸目录。
    #[test]
    fn resolves_system_app_icon_from_icon_theme() {
        if !Path::new("/usr/share/icons/Yaru").is_dir() {
            return;
        }
        let found = resolve_icon_file(Path::new("org.gnome.Calculator")).expect("系统应用图标");
        let image = decode(&found).expect("系统应用图标应能解码");
        assert!(image.width() > 0 && image.pixels().iter().any(|pixel| pixel.a() > 0));
    }

    #[test]
    fn prefers_theme_png_and_falls_back_to_svg_or_odd_size() {
        let root = std::env::temp_dir().join(format!(
            "ossweep-icons-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let icons = root.join("icons");
        let theme_apps = icons.join("MyTheme/48x48/apps");
        let theme_categories = icons.join("MyTheme/48x48/categories");
        let hicolor_small = icons.join("hicolor/16x16/apps");
        let hicolor_odd = icons.join("hicolor/1084x1084/apps");
        let hicolor_svg = icons.join("hicolor/scalable/apps");
        let pixmaps = root.join("pixmaps");
        for dir in [
            &theme_apps,
            &theme_categories,
            &hicolor_small,
            &hicolor_odd,
            &hicolor_svg,
            &pixmaps,
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(
            icons.join("MyTheme/index.theme"),
            "[Icon Theme]\nInherits=hicolor\n",
        )
        .unwrap();
        std::fs::write(theme_apps.join("demo.png"), b"png").unwrap();
        std::fs::write(hicolor_small.join("demo.png"), b"png").unwrap();
        std::fs::write(hicolor_odd.join("big.png"), b"png").unwrap();
        std::fs::write(hicolor_svg.join("vec.svg"), b"<svg/>").unwrap();
        std::fs::write(theme_categories.join("prefs.png"), b"png").unwrap();
        std::fs::write(pixmaps.join("only-pixmap.png"), b"png").unwrap();

        let index = IconIndex::from_roots("MyTheme", &[icons], &[pixmaps]);
        assert_eq!(index.lookup("demo"), Some(theme_apps.join("demo.png")));
        assert_eq!(index.lookup("demo.png"), Some(theme_apps.join("demo.png")));
        assert_eq!(index.lookup("big"), Some(hicolor_odd.join("big.png")));
        assert_eq!(index.lookup("vec"), Some(hicolor_svg.join("vec.svg")));
        assert_eq!(
            index.lookup("prefs"),
            Some(theme_categories.join("prefs.png"))
        );
        assert_eq!(
            index.lookup("only-pixmap"),
            Some(root.join("pixmaps/only-pixmap.png"))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn decodes_svg_icon() {
        let path = std::env::temp_dir().join(format!("ossweep-icon-{}.svg", std::process::id()));
        std::fs::write(
            &path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##,
        )
        .unwrap();
        let image = decode(&path).expect("svg 应能解码");
        assert_eq!((image.width(), image.height()), (64, 64));
        let pixel = image.pixels()[0];
        assert!(
            pixel.r() > 200 && pixel.g() < 30 && pixel.a() > 200,
            "{pixel:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn decodes_installed_svg_and_png_icons() {
        let svg = Path::new("/usr/share/icons/hicolor/scalable/apps/org.gnome.Meld.svg");
        if svg.is_file() {
            let image = decode(svg).expect("系统 SVG 图标应能解码");
            assert!(image.width() > 0 && image.pixels().iter().any(|pixel| pixel.a() > 0));
            let found = resolve_icon_file(Path::new("org.gnome.Meld"));
            assert!(
                found.as_ref().is_some_and(|path| path.is_file()),
                "{found:?}"
            );
        }
        let category =
            Path::new("/usr/share/icons/Yaru/48x48/categories/preferences-system-network.png");
        if category.is_file() {
            let found = resolve_icon_file(Path::new("preferences-system-network"));
            assert!(
                found.as_ref().is_some_and(|path| path.is_file()),
                "{found:?}"
            );
        }
        let odd = Path::new("/usr/share/icons/hicolor/1084x1084/apps/algermusicplayer.png");
        if odd.is_file() {
            let found = resolve_icon_file(Path::new("algermusicplayer"));
            assert!(
                found.as_ref().is_some_and(|path| path.is_file()),
                "{found:?}"
            );
        }
    }

    /// 本机已安装应用里，图标应大多能解析出来。没有桌面文件目录时跳过。
    #[test]
    fn resolves_most_installed_desktop_icons() {
        let mut dirs = vec![
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        ];
        if let Some(home) = std::env::home_dir() {
            dirs.push(home.join(".local/share/applications"));
            dirs.push(home.join(".local/share/flatpak/exports/share/applications"));
        }
        if !dirs.iter().any(|dir| dir.is_dir()) {
            return;
        }

        let mut seen = HashSet::new();
        let mut total = 0;
        let mut misses = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|ext| ext != "desktop") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Some(icon) = desktop_icon(&text) else {
                    continue;
                };
                if !seen.insert(icon.clone()) {
                    continue;
                }
                total += 1;
                if resolve_icon_file(Path::new(&icon)).is_none() {
                    misses.push(format!("{} -> {icon}", path.display()));
                }
            }
        }
        assert!(
            total == 0 || misses.len() * 10 <= total,
            "图标解析失败 {}/{}: {misses:?}",
            misses.len(),
            total
        );
    }

    fn desktop_icon(text: &str) -> Option<String> {
        let body = text.split_once("[Desktop Entry]")?.1;
        let body = body.split("\n[").next().unwrap_or(body);
        let mut icon = None;
        let mut is_app = false;
        let mut hidden = false;
        for line in body.lines().map(str::trim) {
            if let Some(value) = line.strip_prefix("Icon=") {
                icon.get_or_insert_with(|| value.trim().to_owned());
            } else if line == "Type=Application" {
                is_app = true;
            } else if line == "NoDisplay=true" || line == "Hidden=true" {
                hidden = true;
            }
        }
        if !is_app || hidden {
            return None;
        }
        icon.filter(|icon| !icon.is_empty())
    }
}
