mod clean;
mod disk;
mod format;
mod platform;
mod scan;
mod uninstall;

pub use clean::{CleanMode, CleanReport, clean_items};
pub use uninstall::{
    AppAnalysis, AppFile, AppFileKind, InstalledApp, analyze_app, is_app_running,
    list_installed_apps, uninstall_files,
};
pub use disk::{DiskOverview, disk_overview};
pub use format::format_bytes;
pub use platform::{Category, PlatformKind, current_platform};
pub use scan::{ScanItem, ScanProgress, ScanReport, scan, scan_with_progress};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    #[test]
    fn format_bytes_uses_binary_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
    }

    #[test]
    fn scan_measures_temp_cache_tree() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("Caches").join("demo-app");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("blob.bin"), vec![0_u8; 4096]).unwrap();

        let size = scan::path_size(&cache).unwrap();
        assert!(size >= 4096);
        assert!(scan::is_protected_path(Path::new("/")));
        if let Some(home) = std::env::home_dir() {
            assert!(scan::is_protected_path(&home));
        }
        assert!(!scan::is_protected_path(&cache));
    }
}
