use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};

use crate::categories::extract_ext_lower;

pub const APP_VERSION: &str = "1.0.0";

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub name_lower: String,
    pub dir: String,
    pub dir_lower: String,
    pub ext: String,
    pub size: u64,
    pub modified_unix: i64,
    pub is_dir: bool,
}

impl FileEntry {
    pub fn new(name: String, dir: String, size: u64, modified_unix: i64, is_dir: bool) -> Self {
        let name_lower = name.to_lowercase();
        let dir_lower = dir.to_lowercase();
        let ext = if is_dir {
            String::new()
        } else {
            extract_ext_lower(&name)
        };
        Self {
            name,
            name_lower,
            dir,
            dir_lower,
            ext,
            size,
            modified_unix,
            is_dir,
        }
    }

    /// Fast constructor when caller already has lowercased dir (saves allocations).
    pub fn new_with_dir_lower(
        name: String,
        dir: String,
        dir_lower: String,
        size: u64,
        modified_unix: i64,
        is_dir: bool,
    ) -> Self {
        let name_lower = name.to_lowercase();
        let ext = if is_dir {
            String::new()
        } else {
            extract_ext_lower(&name)
        };
        Self {
            name,
            name_lower,
            dir,
            dir_lower,
            ext,
            size,
            modified_unix,
            is_dir,
        }
    }

    pub fn full_path(&self) -> String {
        if self.dir.is_empty() {
            self.name.clone()
        } else if self.dir.ends_with('\\') || self.dir.ends_with('/') {
            format!("{}{}", self.dir, self.name)
        } else {
            format!("{}\\{}", self.dir, self.name)
        }
    }

    pub fn size_display(&self) -> String {
        if self.is_dir {
            String::new()
        } else {
            format_size(self.size)
        }
    }

    pub fn time_display(&self) -> String {
        format_unix_time(self.modified_unix)
    }
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if (bytes as f64) < MB {
        format!("{:.1} KB", bytes as f64 / KB)
    } else if (bytes as f64) < GB {
        format!("{:.2} MB", bytes as f64 / MB)
    } else {
        format!("{:.2} GB", bytes as f64 / GB)
    }
}

pub fn format_unix_time(secs: i64) -> String {
    if secs <= 0 {
        return String::new();
    }
    match Local.timestamp_opt(secs, 0).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M").to_string(),
        None => {
            let utc: DateTime<chrono::Utc> = match chrono::Utc.timestamp_opt(secs, 0).single() {
                Some(d) => d,
                None => return String::new(),
            };
            utc.format("%Y-%m-%d %H:%M").to_string()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Path,
    Size,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

impl SortOrder {
    pub fn toggle(self) -> Self {
        match self {
            SortOrder::Asc => SortOrder::Desc,
            SortOrder::Desc => SortOrder::Asc,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub auto_start: bool,
    pub hotkey: String,
    pub excluded_dirs: Vec<String>,
    pub show_preview: bool,
    /// Map full_path (lowercased) -> color tag index (1..=7)
    pub tags: HashMap<String, u8>,
    #[serde(default)]
    pub default_exclusions_applied: bool,
}

fn default_windows_dir() -> String {
    #[cfg(windows)]
    {
        if let Ok(w) = std::env::var("WINDIR") {
            if !w.trim().is_empty() {
                return w;
            }
        }
    }
    r"C:\Windows".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            auto_start: false,
            hotkey: "Alt+Space".to_string(),
            excluded_dirs: vec![default_windows_dir()],
            show_preview: true,
            tags: HashMap::new(),
            default_exclusions_applied: true,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let p = PathBuf::from(appdata).join("ShanDian");
            let _ = std::fs::create_dir_all(&p);
            return p;
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let p = PathBuf::from(home).join(".config").join("shandian-search");
            let _ = std::fs::create_dir_all(&p);
            return p;
        }
    }
    PathBuf::from(".")
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn excluded_txt_path() -> PathBuf {
    app_data_dir().join("Excluded.txt")
}

pub fn index_cache_path() -> PathBuf {
    app_data_dir().join("finder.db")
}

impl AppConfig {
    pub fn load() -> Self {
        let mut cfg = std::fs::read_to_string(config_path())
            .ok()
            .and_then(|s| serde_json::from_str::<AppConfig>(&s).ok())
            .unwrap_or_default();

        if let Ok(txt) = std::fs::read_to_string(excluded_txt_path()) {
            for line in txt.lines() {
                let t = line.trim();
                if !t.is_empty()
                    && !cfg
                        .excluded_dirs
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(t))
                {
                    cfg.excluded_dirs.push(t.to_string());
                }
            }
        }
        // Apply default Windows system directory exclusion once on upgrade/first run.
        // If the user removes it later in Settings, default_exclusions_applied stays true.
        if !cfg.default_exclusions_applied {
            let win_dir = default_windows_dir();
            if !cfg
                .excluded_dirs
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&win_dir))
            {
                cfg.excluded_dirs.push(win_dir);
            }
            cfg.default_exclusions_applied = true;
            cfg.save();
        }
        cfg
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(config_path(), json);
        }
        let _ = std::fs::write(excluded_txt_path(), self.excluded_dirs.join("\r\n"));
    }

    pub fn is_excluded(&self, dir_lower: &str, full_lower: &str) -> bool {
        self.excluded_dirs.iter().any(|ex| {
            let ex_l = ex.trim_end_matches(['\\', '/']).to_lowercase();
            if ex_l.is_empty() {
                return false;
            }
            dir_lower == ex_l
                || dir_lower.starts_with(&format!("{}\\", ex_l))
                || dir_lower.starts_with(&format!("{}/", ex_l))
                || full_lower == ex_l
                || full_lower.starts_with(&format!("{}\\", ex_l))
                || full_lower.starts_with(&format!("{}/", ex_l))
        })
    }

    pub fn get_tag(&self, full_path: &str) -> u8 {
        self.tags
            .get(&full_path.to_lowercase())
            .copied()
            .unwrap_or(0)
    }

    pub fn set_tag(&mut self, full_path: &str, color_idx: u8) {
        let key = full_path.to_lowercase();
        if color_idx == 0 {
            self.tags.remove(&key);
        } else {
            self.tags.insert(key, color_idx.min(7));
        }
    }
}
