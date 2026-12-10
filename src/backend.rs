//! Application backend handling IPC messages, file I/O, exports, settings, and OS actions.

use std::fs;
use std::path::{Path, PathBuf};

use crate::config::AppConfig;
use crate::json::{self, JsonValue};
use crate::markdown;

pub trait HostActions {
    fn pick_open_file(&mut self) -> Result<Option<PathBuf>, String>;
    fn pick_save_file(&mut self, title: &str, filter_label: &str, filter_ext: &str, default_name: &str) -> Result<Option<PathBuf>, String>;
    fn set_clipboard_text(&mut self, text: &str) -> Result<(), String>;
    fn get_clipboard_text(&mut self) -> Option<String>;
    fn set_window_title(&mut self, title: &str);
    fn set_dark_titlebar(&mut self, dark: bool);
    fn spawn_new_instance(&mut self) -> Result<(), String>;
    fn spawn_instance_with_file(&mut self, path: &Path) -> Result<(), String>;
    fn register_default_md_app(&mut self) -> Result<String, String>;
    fn open_external_url(&mut self, url: &str) -> Result<(), String>;
}

pub struct AppBackend {
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub current_path: Option<PathBuf>,
    pub initial_file: Option<PathBuf>,
}

impl AppBackend {
    pub fn new(config_path: PathBuf, initial_file: Option<PathBuf>) -> Self {
        let config = AppConfig::load_or_default(&config_path);
        Self {
            config,
            config_path,
            current_path: None,
            initial_file,
        }
    }

    fn current_file_name(&self) -> String {
        self.current_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled.md")
            .to_string()
    }

    fn stem_with_ext(&self, ext: &str) -> String {
        let name = self.current_file_name();
        let stem = Path::new(&name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");
        format!("{stem}.{ext}")
    }

    fn err_json(msg: &str) -> String {
        JsonValue::Object(vec![
            ("type".into(), JsonValue::String("error".into())),
            ("message".into(), JsonValue::String(msg.into())),
        ])
        .to_json_string()
    }

    fn toast_json(msg: &str) -> String {
        JsonValue::Object(vec![
            ("type".into(), JsonValue::String("toast".into())),
            ("message".into(), JsonValue::String(msg.into())),
        ])
        .to_json_string()
    }

    fn persist_config(&self) {
        let _ = self.config.save_to(&self.config_path);
    }

    fn open_disk_file(&mut self, path: &Path) -> Result<(String, String), String> {
        let content = fs::read_to_string(path).map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let p_str = canonical.to_string_lossy().to_string();
        self.config.push_recent(&p_str);
        self.persist_config();
        self.current_path = Some(canonical);
        Ok((self.current_file_name(), content))
    }

    fn write_disk_file(&mut self, path: &Path, content: &str) -> Result<String, String> {
        fs::write(path, content).map_err(|e| format!("Failed to save {}: {e}", path.display()))?;
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let p_str = canonical.to_string_lossy().to_string();
        self.config.push_recent(&p_str);
        self.persist_config();
        self.current_path = Some(canonical);
        Ok(self.current_file_name())
    }

    pub fn handle_message(&mut self, raw: &str, host: &mut dyn HostActions) -> Option<String> {
        let Ok(parsed) = json::parse(raw) else {
            return Some(Self::err_json("Malformed IPC payload"));
        };
        // Handle double-encoded string fallback if JS ever sends a string
        let val = if let Some(s) = parsed.as_str() {
            match json::parse(s) {
                Ok(inner) => inner,
                Err(_) => return Some(Self::err_json("Malformed inner IPC payload")),
            }
        } else {
            parsed
        };

        let msg_type = val.get("type").and_then(JsonValue::as_str)?;
        match msg_type {
            "ready" => {
                host.set_dark_titlebar(self.config.theme_dark);
                let mut file_name = "Untitled.md".to_string();
                let mut content = String::new();
                let mut has_path = false;

                if let Some(init_path) = self.initial_file.take() {
                    match self.open_disk_file(&init_path) {
                        Ok((name, text)) => {
                            file_name = name;
                            content = text;
                            has_path = true;
                        }
                        Err(err) => {
                            return Some(
                                JsonValue::Object(vec![
                                    ("type".into(), JsonValue::String("init".into())),
                                    ("config".into(), self.config.to_json_value()),
                                    ("recent".into(), self.config.visible_recent_json()),
                                    ("fileName".into(), JsonValue::String(file_name)),
                                    ("content".into(), JsonValue::String(String::new())),
                                    ("hasPath".into(), JsonValue::Bool(false)),
                                    ("error".into(), JsonValue::String(err)),
                                ])
                                .to_json_string(),
                            );
                        }
                    }
                }
                host.set_window_title(&format!("MarkOne - {file_name}"));
                Some(
                    JsonValue::Object(vec![
                        ("type".into(), JsonValue::String("init".into())),
                        ("config".into(), self.config.to_json_value()),
                        ("recent".into(), self.config.visible_recent_json()),
                        ("fileName".into(), JsonValue::String(file_name)),
                        ("content".into(), JsonValue::String(content)),
                        ("hasPath".into(), JsonValue::Bool(has_path)),
                    ])
                    .to_json_string(),
                )
            }
            "file_new" => {
                self.current_path = None;
                host.set_window_title("MarkOne - Untitled.md");
                None
            }
            "file_open" => {
                let open_in_new = val
                    .get("openInNewWindow")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false);
                match host.pick_open_file() {
                    Ok(Some(path)) => {
                        if open_in_new {
                            if !path.is_file() {
                                return Some(Self::err_json(&format!(
                                    "File does not exist: {}",
                                    path.display()
                                )));
                            }
                            let canonical =
                                fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                            self.config
                                .push_recent(&canonical.to_string_lossy());
                            self.persist_config();
                            if let Err(e) = host.spawn_instance_with_file(&canonical) {
                                return Some(Self::err_json(&e));
                            }
                            Some(
                                JsonValue::Object(vec![
                                    ("type".into(), JsonValue::String("recent_updated".into())),
                                    ("recent".into(), self.config.visible_recent_json()),
                                ])
                                .to_json_string(),
                            )
                        } else {
                            match self.open_disk_file(&path) {
                                Ok((name, content)) => {
                                    host.set_window_title(&format!("MarkOne - {name}"));
                                    Some(
                                        JsonValue::Object(vec![
                                            (
                                                "type".into(),
                                                JsonValue::String("document_loaded".into()),
                                            ),
                                            ("fileName".into(), JsonValue::String(name)),
                                            ("content".into(), JsonValue::String(content)),
                                            ("hasPath".into(), JsonValue::Bool(true)),
                                            ("recent".into(), self.config.visible_recent_json()),
                                        ])
                                        .to_json_string(),
                                    )
                                }
                                Err(e) => Some(Self::err_json(&e)),
                            }
                        }
                    }
                    Ok(None) => None,
                    Err(e) => Some(Self::err_json(&e)),
                }
            }
            "open_path_new_instance" => {
                let Some(path_str) = val.get("path").and_then(JsonValue::as_str) else {
                    return Some(Self::err_json("Missing file path"));
                };
                let p = Path::new(path_str);
                if !p.is_file() {
                    return Some(Self::err_json(&format!(
                        "Failed to open {}: file not found",
                        p.display()
                    )));
                }
                let canonical = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
                self.config.push_recent(&canonical.to_string_lossy());
                self.persist_config();
                match host.spawn_instance_with_file(&canonical) {
                    Ok(()) => Some(
                        JsonValue::Object(vec![
                            ("type".into(), JsonValue::String("recent_updated".into())),
                            ("recent".into(), self.config.visible_recent_json()),
                        ])
                        .to_json_string(),
                    ),
                    Err(e) => Some(Self::err_json(&e)),
                }
            }
            "file_open_path" => {
                let Some(path_str) = val.get("path").and_then(JsonValue::as_str) else {
                    return Some(Self::err_json("Missing file path"));
                };
                match self.open_disk_file(Path::new(path_str)) {
                    Ok((name, content)) => {
                        host.set_window_title(&format!("MarkOne - {name}"));
                        Some(
                            JsonValue::Object(vec![
                                ("type".into(), JsonValue::String("document_loaded".into())),
                                ("fileName".into(), JsonValue::String(name)),
                                ("content".into(), JsonValue::String(content)),
                                ("hasPath".into(), JsonValue::Bool(true)),
                                ("recent".into(), self.config.visible_recent_json()),
                            ])
                            .to_json_string(),
                        )
                    }
                    Err(e) => Some(Self::err_json(&e)),
                }
            }
            "file_save" | "file_save_as" | "autosave" => {
                let content = val
                    .get("content")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("");
                let silent = msg_type == "autosave";
                let target_path = if msg_type == "file_save_as" {
                    match host.pick_save_file(
                        "Save Markdown As",
                        "Markdown",
                        "*.md",
                        &self.current_file_name(),
                    ) {
                        Ok(Some(p)) => p,
                        Ok(None) => return None,
                        Err(e) => return Some(Self::err_json(&e)),
                    }
                } else if let Some(existing) = self.current_path.clone() {
                    existing
                } else if silent {
                    return None;
                } else {
                    match host.pick_save_file(
                        "Save Markdown",
                        "Markdown",
                        "*.md",
                        &self.current_file_name(),
                    ) {
                        Ok(Some(p)) => p,
                        Ok(None) => return None,
                        Err(e) => return Some(Self::err_json(&e)),
                    }
                };

                match self.write_disk_file(&target_path, content) {
                    Ok(name) => {
                        host.set_window_title(&format!("MarkOne - {name}"));
                        Some(
                            JsonValue::Object(vec![
                                ("type".into(), JsonValue::String("file_saved".into())),
                                ("fileName".into(), JsonValue::String(name)),
                                ("hasPath".into(), JsonValue::Bool(true)),
                                ("silent".into(), JsonValue::Bool(silent)),
                                ("recent".into(), self.config.visible_recent_json()),
                            ])
                            .to_json_string(),
                        )
                    }
                    Err(e) => Some(Self::err_json(&e)),
                }
            }
            "export_txt" => {
                let content = val
                    .get("content")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("");
                let default_name = self.stem_with_ext("txt");
                match host.pick_save_file("Export Plain Text", "Text File", "*.txt", &default_name) {
                    Ok(Some(path)) => match fs::write(&path, content) {
                        Ok(()) => Some(Self::toast_json("Exported TXT successfully!")),
                        Err(e) => Some(Self::err_json(&format!("Failed to export TXT: {e}"))),
                    },
                    Ok(None) => None,
                    Err(e) => Some(Self::err_json(&e)),
                }
            }
            "export_html" => {
                let content = val
                    .get("content")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("");
                let default_name = self.stem_with_ext("html");
                let html = markdown::export_standalone_html(
                    &self.current_file_name(),
                    content,
                    self.config.theme_dark,
                );
                match host.pick_save_file("Export HTML", "HTML File", "*.html", &default_name) {
                    Ok(Some(path)) => match fs::write(&path, html) {
                        Ok(()) => Some(Self::toast_json("Exported HTML successfully!")),
                        Err(e) => Some(Self::err_json(&format!("Failed to export HTML: {e}"))),
                    },
                    Ok(None) => None,
                    Err(e) => Some(Self::err_json(&e)),
                }
            }
            "copy_text" => {
                let text = val.get("text").and_then(JsonValue::as_str).unwrap_or("");
                if let Err(e) = host.set_clipboard_text(text) {
                    Some(Self::err_json(&e))
                } else {
                    None
                }
            }
            "paste_text" => {
                let text = host.get_clipboard_text().unwrap_or_default();
                Some(
                    JsonValue::Object(vec![
                        ("type".into(), JsonValue::String("paste_result".into())),
                        ("text".into(), JsonValue::String(text)),
                    ])
                    .to_json_string(),
                )
            }
            "update_settings" => {
                let prev_dark = self.config.theme_dark;
                let prev_limit = self.config.recent_limit;
                self.config.apply_patch(&val);
                self.persist_config();
                if self.config.theme_dark != prev_dark {
                    host.set_dark_titlebar(self.config.theme_dark);
                }
                if self.config.recent_limit != prev_limit {
                    Some(
                        JsonValue::Object(vec![
                            ("type".into(), JsonValue::String("recent_updated".into())),
                            ("recent".into(), self.config.visible_recent_json()),
                        ])
                        .to_json_string(),
                    )
                } else {
                    None
                }
            }
            "update_title" => {
                if let Some(title) = val.get("title").and_then(JsonValue::as_str) {
                    host.set_window_title(title);
                }
                None
            }
            "new_instance" => match host.spawn_new_instance() {
                Ok(()) => None,
                Err(e) => Some(Self::err_json(&e)),
            },
            "set_default_app" => match host.register_default_md_app() {
                Ok(msg) => Some(Self::toast_json(&msg)),
                Err(e) => Some(Self::err_json(&e)),
            },
            "open_external_url" => {
                if let Some(url) = val.get("url").and_then(JsonValue::as_str) {
                    if let Err(e) = host.open_external_url(url) {
                        return Some(Self::err_json(&e));
                    }
                }
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestHost {
        open_choice: Option<PathBuf>,
        save_choice: Option<PathBuf>,
        clipboard: String,
        title: String,
        dark_bar: bool,
        spawned_files: Vec<PathBuf>,
    }

    impl Default for TestHost {
        fn default() -> Self {
            Self {
                open_choice: None,
                save_choice: None,
                clipboard: String::new(),
                title: String::new(),
                dark_bar: true,
                spawned_files: Vec::new(),
            }
        }
    }

    impl HostActions for TestHost {
        fn pick_open_file(&mut self) -> Result<Option<PathBuf>, String> {
            Ok(self.open_choice.clone())
        }
        fn pick_save_file(&mut self, _: &str, _: &str, _: &str, _: &str) -> Result<Option<PathBuf>, String> {
            Ok(self.save_choice.clone())
        }
        fn set_clipboard_text(&mut self, text: &str) -> Result<(), String> {
            self.clipboard = text.to_string();
            Ok(())
        }
        fn get_clipboard_text(&mut self) -> Option<String> {
            Some(self.clipboard.clone())
        }
        fn set_window_title(&mut self, title: &str) {
            self.title = title.to_string();
        }
        fn set_dark_titlebar(&mut self, dark: bool) {
            self.dark_bar = dark;
        }
        fn spawn_new_instance(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn spawn_instance_with_file(&mut self, path: &Path) -> Result<(), String> {
            self.spawned_files.push(path.to_path_buf());
            Ok(())
        }
        fn register_default_md_app(&mut self) -> Result<String, String> {
            Ok("Registered".into())
        }
        fn open_external_url(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn real_disk_save_open_export_and_error_handling() {
        let dir = std::env::temp_dir().join("markone_backend_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cfg_path = dir.join("config.json");
        let md_path = dir.join("sample.md");
        let html_path = dir.join("sample.html");
        let missing_path = dir.join("does_not_exist.md");

        let mut backend = AppBackend::new(cfg_path.clone(), None);
        let mut host = TestHost::default();
        host.save_choice = Some(md_path.clone());

        // Ready
        let init_resp = backend.handle_message(r#"{"type":"ready"}"#, &mut host).unwrap();
        let init_val = json::parse(&init_resp).unwrap();
        assert_eq!(init_val.get("type").and_then(JsonValue::as_str), Some("init"));

        // Save to real file
        let save_req = JsonValue::Object(vec![
            ("type".into(), JsonValue::String("file_save".into())),
            ("content".into(), JsonValue::String("# Hello\n\n**World**".into())),
        ])
        .to_json_string();
        let save_resp = backend.handle_message(&save_req, &mut host).unwrap();
        let save_val = json::parse(&save_resp).unwrap();
        assert_eq!(save_val.get("fileName").and_then(JsonValue::as_str), Some("sample.md"));
        assert_eq!(fs::read_to_string(&md_path).unwrap(), "# Hello\n\n**World**");

        // Export HTML to real file
        host.save_choice = Some(html_path.clone());
        let exp_req = JsonValue::Object(vec![
            ("type".into(), JsonValue::String("export_html".into())),
            ("content".into(), JsonValue::String("# Hello\n\n**World**".into())),
        ])
        .to_json_string();
        let exp_resp = backend.handle_message(&exp_req, &mut host).unwrap();
        assert!(exp_resp.contains("Exported HTML"));
        let exported = fs::read_to_string(&html_path).unwrap();
        assert!(exported.contains("<h1>Hello</h1>"));
        assert!(exported.contains("<strong>World</strong>"));

        // Open missing file returns honest error
        let err_req = JsonValue::Object(vec![
            ("type".into(), JsonValue::String("file_open_path".into())),
            ("path".into(), JsonValue::String(missing_path.to_string_lossy().into())),
        ])
        .to_json_string();
        let err_resp = backend.handle_message(&err_req, &mut host).unwrap();
        let err_val = json::parse(&err_resp).unwrap();
        assert_eq!(err_val.get("type").and_then(JsonValue::as_str), Some("error"));

        // Open in new window keeps current_path untouched
        let second_path = dir.join("second.md");
        fs::write(&second_path, "# Second").unwrap();
        host.open_choice = Some(second_path.clone());
        let open_new_resp = backend
            .handle_message(r#"{"type":"file_open","openInNewWindow":true}"#, &mut host)
            .unwrap();
        assert!(open_new_resp.contains("recent_updated"));
        assert_eq!(host.spawned_files.len(), 1);
        assert_eq!(backend.current_path.as_ref().unwrap().file_name().unwrap(), "sample.md");

        // open_path_new_instance on missing file returns honest error
        let missing_new_req = JsonValue::Object(vec![
            ("type".into(), JsonValue::String("open_path_new_instance".into())),
            ("path".into(), JsonValue::String(missing_path.to_string_lossy().into())),
        ])
        .to_json_string();
        let missing_new_resp = backend.handle_message(&missing_new_req, &mut host).unwrap();
        assert_eq!(
            json::parse(&missing_new_resp).unwrap().get("type").and_then(JsonValue::as_str),
            Some("error")
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
