//! 应用图标解码：把 `.icns`（macOS）或 PNG/SVG 之外的常见位图（Linux）转成 egui 纹理。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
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
    let home = std::env::home_dir();
    let mut roots = vec![
        PathBuf::from("/usr/share/icons/hicolor"),
        PathBuf::from("/usr/local/share/icons/hicolor"),
    ];
    if let Some(home) = &home {
        roots.insert(0, home.join(".local/share/icons/hicolor"));
    }
    for root in roots {
        for size in ["64x64", "128x128", "48x48", "256x256", "32x32"] {
            for ext in ["png", "jpg"] {
                let candidate = root.join(size).join("apps").join(format!("{name}.{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    for dir in ["/usr/share/pixmaps", "/usr/local/share/pixmaps"] {
        for ext in ["png", "jpg", "xpm"] {
            let candidate = Path::new(dir).join(format!("{name}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn decode(path: &Path) -> Option<egui::ColorImage> {
    let is_icns = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("icns"));
    let rgba = if is_icns {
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
    Some(egui::ColorImage::from_rgba_unmultiplied(size, resized.as_raw()))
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
