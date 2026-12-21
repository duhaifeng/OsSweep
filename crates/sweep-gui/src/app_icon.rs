//! 应用图标：窗口、侧边栏和 Dock 共用 `assets/ossweep.png`。

use std::sync::Arc;

const PNG: &[u8] = include_bytes!("../../../assets/ossweep.png");

/// Dock 里图案占画布的比例，要和 `assets/mac_icon.py` 里的 `ICON_SCALE` 一致。
#[cfg(target_os = "macos")]
const DOCK_ICON_SCALE: f32 = 0.83;

/// 解码后的 RGBA 图标。
fn decode_rgba() -> Option<image::RgbaImage> {
    image::load_from_memory(PNG)
        .ok()
        .map(|image| image.into_rgba8())
}

/// 给窗口用的图标数据。
///
/// eframe 在 macOS 上会拿它直接设置 Dock 图标，而 Dock 不会自己留边距，
/// 所以这里先缩小并留出透明边，和 `.app` 里的 `.icns` 大小一致。
pub fn window_icon() -> Option<Arc<egui::IconData>> {
    let rgba = decode_rgba()?;
    #[cfg(target_os = "macos")]
    let rgba = pad_icon(&rgba, DOCK_ICON_SCALE);
    Some(Arc::new(egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    }))
}

/// 把图标载入 egui，供侧边栏绘制。
pub fn load_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let rgba = decode_rgba()?;
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ctx.load_texture(
        "ossweep-app-icon",
        egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
        egui::TextureOptions::LINEAR,
    ))
}

#[cfg(target_os = "macos")]
fn pad_icon(rgba: &image::RgbaImage, scale: f32) -> image::RgbaImage {
    let (width, height) = rgba.dimensions();
    let mut canvas = image::RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 0]));
    let new_width = ((width as f32) * scale).round().max(1.0) as u32;
    let new_height = ((height as f32) * scale).round().max(1.0) as u32;
    let resized = image::imageops::resize(
        rgba,
        new_width,
        new_height,
        image::imageops::FilterType::Lanczos3,
    );
    let x = ((width - new_width) / 2) as i64;
    let y = ((height - new_height) / 2) as i64;
    image::imageops::overlay(&mut canvas, &resized, x, y);
    canvas
}
