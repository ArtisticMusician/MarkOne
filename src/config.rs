//! Persistent application configuration and recent-files list.

use std::fs;
use std::path::{Path, PathBuf};

use crate::json::{self, JsonValue};

pub const MAX_RECENT_STORED: usize = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
    pub theme_dark: bool,
    pub recent_limit: usize,
    pub split_ratio: f64,
    pub undo_limit: usize,
    pub zoom_pct: u32,
    pub autosave: bool,
    pub spellcheck: bool,
    pub scroll_synced: bool,
    pub recent_files: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_dark: true,
            recent_limit: 5,
            split_ratio: 50.0,
            undo_limit: 100,
            zoom_pct: 100,
            autosave: false,
            spellcheck: true,
            scroll_synced: true,
            recent_files: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn default_config_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("MarkOne").join("config.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".config")
                    .join("markone")
                    .join("config.json");
            }
        }
        PathBuf::from("markone_config.json")
    }

    pub fn load_from(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let val = json::parse(&raw)?;
        let mut cfg = Self::default();
        cfg.apply_patch(&val);
        if let Some(arr) = val.get("recentFiles").and_then(JsonValue::as_array) {
            for item in arr {
                if let Some(p) = item.as_str() {
                    if !p.trim().is_empty() && cfg.recent_files.len() < MAX_RECENT_STORED {
                        cfg.recent_files.push(p.to_string());
                    }
                }
            }
        }
        Ok(cfg)
    }

    pub fn load_or_default(path: &Path) -> Self {
        Self::load_from(path).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let encoded = self.to_json_value().to_json_string();
        fs::write(path, encoded).map_err(|e| e.to_string())
    }

    pub fn push_recent(&mut self, path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return;
        }
        self.recent_files
            .retain(|existing| !existing.eq_ignore_ascii_case(trimmed));
        self.recent_files.insert(0, trimmed.to_string());
        if self.recent_files.len() > MAX_RECENT_STORED {
            self.recent_files.truncate(MAX_RECENT_STORED);
        }
    }

    pub fn visible_recent(&self) -> &[String] {
        let count = self.recent_limit.min(self.recent_files.len());
        &self.recent_files[..count]
    }

    pub fn apply_patch(&mut self, obj: &JsonValue) {
        if let Some(v) = obj.get("themeDark").and_then(JsonValue::as_bool) {
            self.theme_dark = v;
        }
        if let Some(v) = obj.get("recentLimit").and_then(JsonValue::as_u64) {
            self.recent_limit = (v as usize).min(15);
        }
        if let Some(v) = obj.get("splitRatio").and_then(JsonValue::as_f64) {
            if v.is_finite() {
                self.split_ratio = v.clamp(20.0, 80.0);
            }
        }
        if let Some(v) = obj.get("undoLimit").and_then(JsonValue::as_u64) {
            self.undo_limit = (v as usize).clamp(10, 1000);
        }
        if let Some(v) = obj.get("zoomPct").and_then(JsonValue::as_u64) {
            self.zoom_pct = (v as u32).clamp(50, 300);
        }
        if let Some(v) = obj.get("autosave").and_then(JsonValue::as_bool) {
            self.autosave = v;
        }
        if let Some(v) = obj.get("spellcheck").and_then(JsonValue::as_bool) {
            self.spellcheck = v;
        }
        if let Some(v) = obj.get("scrollSynced").and_then(JsonValue::as_bool) {
            self.scroll_synced = v;
        }
    }

    pub fn to_json_value(&self) -> JsonValue {
        let recent_arr = self
            .recent_files
            .iter()
            .map(|s| JsonValue::String(s.clone()))
            .collect();
        JsonValue::Object(vec![
            ("themeDark".into(), JsonValue::Bool(self.theme_dark)),
            ("recentLimit".into(), JsonValue::Number(self.recent_limit as f64)),
            ("splitRatio".into(), JsonValue::Number(self.split_ratio)),
            ("undoLimit".into(), JsonValue::Number(self.undo_limit as f64)),
            ("zoomPct".into(), JsonValue::Number(self.zoom_pct as f64)),
            ("autosave".into(), JsonValue::Bool(self.autosave)),
            ("spellcheck".into(), JsonValue::Bool(self.spellcheck)),
            ("scrollSynced".into(), JsonValue::Bool(self.scroll_synced)),
            ("recentFiles".into(), JsonValue::Array(recent_arr)),
        ])
    }

    pub fn visible_recent_json(&self) -> JsonValue {
        let items = self
            .visible_recent()
            .iter()
            .map(|p| {
                let name = Path::new(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(p.as_str())
                    .to_string();
                JsonValue::Object(vec![
                    ("path".into(), JsonValue::String(p.clone())),
                    ("name".into(), JsonValue::String(name)),
                ])
            })
            .collect();
        JsonValue::Array(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_and_recent_dedup() {
        let dir = std::env::temp_dir().join("markone_cfg_test");
        let _ = fs::remove_dir_all(&dir);
        let cfg_path = dir.join("config.json");

        let mut cfg = AppConfig::default();
        cfg.theme_dark = false;
        cfg.recent_limit = 3;
        cfg.zoom_pct = 150;
        cfg.autosave = true;
        cfg.push_recent(r"D:\notes\a.md");
        cfg.push_recent(r"D:\notes\b.md");
        cfg.push_recent(r"D:\notes\A.md"); // dedup case-insensitive
        assert_eq!(cfg.recent_files, vec![r"D:\notes\A.md", r"D:\notes\b.md"]);

        cfg.save_to(&cfg_path).unwrap();
        let loaded = AppConfig::load_from(&cfg_path).unwrap();
        assert_eq!(loaded, cfg);

        // Corrupt JSON returns Err
        fs::write(&cfg_path, "{not valid json").unwrap();
        assert!(AppConfig::load_from(&cfg_path).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
