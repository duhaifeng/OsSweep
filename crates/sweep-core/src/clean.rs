use crate::scan::{ScanItem, is_protected_path};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanMode {
    Trash,
    Permanent,
}

#[derive(Debug, Clone, Default)]
pub struct CleanReport {
    pub removed: usize,
    pub failed: usize,
    pub bytes: u64,
    pub errors: Vec<String>,
}

pub fn clean_items(items: &[ScanItem]) -> CleanReport {
    let mut report = CleanReport::default();

    for item in items.iter().filter(|item| item.selected) {
        match clean_path(&item.path, item.clean_mode) {
            Ok(()) => {
                report.removed += 1;
                report.bytes = report.bytes.saturating_add(item.bytes);
            }
            Err(error) => {
                report.failed += 1;
                report
                    .errors
                    .push(format!("{}: {error}", item.path.display()));
            }
        }
    }

    report
}

pub(crate) fn clean_path(path: &Path, mode: CleanMode) -> Result<(), String> {
    if is_protected_path(path) {
        return Err("protected path, skipped".into());
    }
    if !path.exists() {
        return Err("path does not exist".into());
    }

    match mode {
        CleanMode::Trash => trash::delete(path).map_err(|error| error.to_string()),
        CleanMode::Permanent => remove_permanent(path).map_err(|error| error.to_string()),
    }
}

fn remove_permanent(path: &Path) -> std::io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}
