//! MS Word 365 tarzı kalıcı kullanıcı ayarları (`%LOCALAPPDATA%\AnvilWrite\settings.json`).

use std::fs;
use std::path::PathBuf;

use anvilwrite_core::PageSize;
use serde::{Deserialize, Serialize};

use crate::theme::ThemeMode;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub default_font: String,
    pub default_font_size: f32,
    pub author_name: String,
    pub default_page_size: PageSize,
    pub show_ruler: bool,
    pub show_navigation_pane: bool,
    pub show_formatting_marks: bool,
    pub show_status_bar: bool,
    pub dark_page_in_dark_mode: bool,
    pub confirm_unsaved_on_close: bool,
    pub auto_check_updates: bool,
    pub auto_recover_minutes: u32,
    pub auto_format_as_you_type: bool,
    pub live_spellcheck: bool,
    pub recent_files: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "Kullanıcı".to_string());
        Self {
            theme: ThemeMode::Dark,
            default_font: "Calibri".to_string(),
            default_font_size: 11.0,
            author_name: user,
            default_page_size: PageSize::A4,
            show_ruler: true,
            show_navigation_pane: true,
            show_formatting_marks: false,
            show_status_bar: true,
            dark_page_in_dark_mode: false,
            confirm_unsaved_on_close: true,
            auto_check_updates: true,
            auto_recover_minutes: 5,
            auto_format_as_you_type: true,
            live_spellcheck: true,
            recent_files: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn user_dict_path() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("AnvilWrite").join("user_dict.txt")
    }

    pub fn load_user_dictionary() -> Vec<String> {
        fs::read_to_string(Self::user_dict_path())
            .map(|s| {
                s.lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn save_user_dictionary(words: &[String]) {
        let path = Self::user_dict_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, words.join("\n"));
    }
    pub fn config_path() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("AnvilWrite").join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw) {
                parsed.default_font_size = parsed.default_font_size.clamp(8.0, 36.0);
                parsed.auto_recover_minutes = parsed.auto_recover_minutes.clamp(1, 60);
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn push_recent_file(&mut self, path_str: &str) {
        self.recent_files.retain(|p| !p.eq_ignore_ascii_case(path_str));
        self.recent_files.insert(0, path_str.to_string());
        self.recent_files.truncate(10);
    }
}
