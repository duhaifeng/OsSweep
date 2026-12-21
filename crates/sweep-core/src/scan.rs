use crate::platform::{Category, JunkRule, ScanMode, junk_rules};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use walkdir::WalkDir;

const MIN_ITEM_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone)]
pub struct ScanItem {
    pub id: String,
    pub category: Category,
    pub title: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub selected: bool,
    pub clean_mode: crate::CleanMode,
}

#[derive(Debug, Clone, Default)]
pub struct ScanProgress {
    pub current_path: String,
    pub bytes_found: u64,
    pub rules_done: usize,
    pub rules_total: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    pub items: Vec<ScanItem>,
    pub skipped: usize,
    pub elapsed_ms: u128,
}

impl ScanReport {
    pub fn total_bytes(&self) -> u64 {
        self.items.iter().map(|item| item.bytes).sum()
    }

    pub fn selected_bytes(&self) -> u64 {
        self.items
            .iter()
            .filter(|item| item.selected)
            .map(|item| item.bytes)
            .sum()
    }
}

pub fn scan() -> ScanReport {
    scan_with_progress(|_| {}, &AtomicBool::new(false))
}

pub fn scan_with_progress(
    mut on_progress: impl FnMut(&ScanProgress),
    cancel: &AtomicBool,
) -> ScanReport {
    let started = Instant::now();
    let rules = junk_rules();
    let mut report = ScanReport {
        items: Vec::new(),
        skipped: 0,
        elapsed_ms: 0,
    };
    let mut progress = ScanProgress {
        rules_total: rules.len(),
        ..ScanProgress::default()
    };

    for (index, rule) in rules.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        progress.rules_done = index;
        progress.current_path = rule.path.display().to_string();
        on_progress(&progress);

        if !rule.path.exists() {
            continue;
        }

        match rule.mode {
            ScanMode::Whole => match path_size(&rule.path) {
                Ok(bytes) if bytes >= MIN_ITEM_BYTES => {
                    report
                        .items
                        .push(item_from_rule(rule, rule.path.clone(), bytes));
                    progress.bytes_found = report.total_bytes();
                }
                Ok(_) => {}
                Err(_) => report.skipped += 1,
            },
            ScanMode::Children => match fs::read_dir(&rule.path) {
                Ok(entries) => {
                    for entry in entries.flatten() {
                        if cancel.load(Ordering::Relaxed) {
                            break;
                        }
                        let path = entry.path();
                        progress.current_path = path.display().to_string();
                        on_progress(&progress);
                        match path_size(&path) {
                            Ok(bytes) if bytes >= MIN_ITEM_BYTES => {
                                report.items.push(item_from_rule(rule, path, bytes));
                                progress.bytes_found = report.total_bytes();
                                on_progress(&progress);
                            }
                            Ok(_) => {}
                            Err(_) => report.skipped += 1,
                        }
                    }
                }
                Err(_) => report.skipped += 1,
            },
        }
    }

    report.items.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    report.elapsed_ms = started.elapsed().as_millis();
    progress.rules_done = progress.rules_total;
    progress.current_path.clear();
    on_progress(&progress);
    report
}

pub fn path_size(path: &Path) -> std::io::Result<u64> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        return Ok(0);
    }
    if metadata.is_file() {
        return Ok(metadata.len());
    }

    let mut total = 0_u64;
    for entry in WalkDir::new(path).follow_links(false).into_iter() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    Ok(total)
}

pub fn is_protected_path(path: &Path) -> bool {
    let Some(home) = std::env::home_dir() else {
        return true;
    };

    let protected = [
        PathBuf::from("/"),
        home.clone(),
        home.join("Library"),
        home.join("Library/Caches"),
        home.join("Library/Logs"),
        home.join(".Trash"),
        home.join(".cache"),
        home.join(".local"),
        home.join(".local/share"),
        home.join(".local/share/Trash"),
        home.join(".local/share/Trash/files"),
        home.join("Documents"),
        home.join("Desktop"),
        home.join("Downloads"),
    ];

    protected.iter().any(|item| path == item)
}

fn item_from_rule(rule: &JunkRule, path: PathBuf, bytes: u64) -> ScanItem {
    let title = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    ScanItem {
        id: path.display().to_string(),
        category: rule.category,
        title,
        path,
        bytes,
        selected: rule.default_selected,
        clean_mode: rule.clean_mode,
    }
}
