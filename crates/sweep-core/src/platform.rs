use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Cache,
    Log,
    Trash,
    Developer,
    Package,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Self::Cache => "系统缓存",
            Self::Log => "日志",
            Self::Trash => "废纸篓",
            Self::Developer => "开发者缓存",
            Self::Package => "包管理缓存",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Cache => "应用和系统产生的可重建缓存",
            Self::Log => "过期日志，删除后不影响日常使用",
            Self::Trash => "已丢进废纸篓的文件，清理后无法恢复",
            Self::Developer => "编译产物和工具链缓存，下次构建会重新生成",
            Self::Package => "npm、Cargo、Homebrew 等下载缓存",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformKind {
    MacOs,
    Linux,
    Other,
}

pub fn current_platform() -> PlatformKind {
    if cfg!(target_os = "macos") {
        PlatformKind::MacOs
    } else if cfg!(target_os = "linux") {
        PlatformKind::Linux
    } else {
        PlatformKind::Other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanMode {
    Whole,
    Children,
}

#[derive(Debug, Clone)]
pub struct JunkRule {
    pub category: Category,
    pub path: PathBuf,
    pub mode: ScanMode,
    pub default_selected: bool,
    pub clean_mode: super::CleanMode,
}

pub fn junk_rules() -> Vec<JunkRule> {
    let Some(home) = std::env::home_dir() else {
        return Vec::new();
    };

    match current_platform() {
        PlatformKind::MacOs => macos_rules(&home),
        PlatformKind::Linux => linux_rules(&home),
        PlatformKind::Other => Vec::new(),
    }
}

fn macos_rules(home: &Path) -> Vec<JunkRule> {
    vec![
        children(Category::Cache, home.join("Library/Caches"), true),
        children(Category::Log, home.join("Library/Logs"), true),
        JunkRule {
            category: Category::Trash,
            path: home.join(".Trash"),
            mode: ScanMode::Children,
            default_selected: false,
            clean_mode: super::CleanMode::Permanent,
        },
        children(
            Category::Developer,
            home.join("Library/Developer/Xcode/DerivedData"),
            true,
        ),
        children(
            Category::Developer,
            home.join("Library/Developer/CoreSimulator/Caches"),
            true,
        ),
        whole(
            Category::Package,
            home.join(".npm/_cacache"),
            true,
            super::CleanMode::Trash,
        ),
        whole(
            Category::Package,
            home.join(".cargo/registry/cache"),
            false,
            super::CleanMode::Trash,
        ),
        whole(
            Category::Package,
            home.join(".cache"),
            true,
            super::CleanMode::Trash,
        ),
    ]
}

fn linux_rules(home: &Path) -> Vec<JunkRule> {
    vec![
        children(Category::Cache, home.join(".cache"), true),
        children(Category::Log, home.join(".local/share/logs"), true),
        JunkRule {
            category: Category::Trash,
            path: home.join(".local/share/Trash/files"),
            mode: ScanMode::Children,
            default_selected: false,
            clean_mode: super::CleanMode::Permanent,
        },
        whole(
            Category::Developer,
            home.join(".cargo/registry/cache"),
            false,
            super::CleanMode::Trash,
        ),
        whole(
            Category::Package,
            home.join(".npm/_cacache"),
            true,
            super::CleanMode::Trash,
        ),
        whole(
            Category::Package,
            home.join(".local/share/pnpm/store"),
            false,
            super::CleanMode::Trash,
        ),
    ]
}

fn children(category: Category, path: PathBuf, default_selected: bool) -> JunkRule {
    JunkRule {
        category,
        path,
        mode: ScanMode::Children,
        default_selected,
        clean_mode: super::CleanMode::Trash,
    }
}

fn whole(
    category: Category,
    path: PathBuf,
    default_selected: bool,
    clean_mode: super::CleanMode,
) -> JunkRule {
    JunkRule {
        category,
        path,
        mode: ScanMode::Whole,
        default_selected,
        clean_mode,
    }
}
