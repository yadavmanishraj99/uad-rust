//! App settings for the UAD WinUI debloater (v3).
//!
//! Every option on the Settings page is a real, persisted setting —
//! nothing here is decorative. Settings live in a JSON file under the
//! user's config directory:
//! `%APPDATA%\uad-winui\settings.json` on Windows,
//! `~/.config/uad-winui/settings.json` elsewhere.
//! Changing a setting applies immediately and is saved at once; there is
//! no Save button (Windows Settings guidance).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn index(self) -> usize {
        match self {
            ThemeChoice::System => 0,
            ThemeChoice::Light => 1,
            ThemeChoice::Dark => 2,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => ThemeChoice::Light,
            2 => ThemeChoice::Dark,
            _ => ThemeChoice::System,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: ThemeChoice,
    /// Empty = `adb` on PATH.
    pub adb_path: String,
    /// Empty = default backups folder under the config directory.
    pub backup_folder: String,
    pub default_disable: bool,
    pub ask_before_batch: bool,
    pub include_uninstalled: bool,
    pub show_unsafe: bool,
    pub expert_mode: bool,
    pub snapshot_before_batch: bool,
    pub confirm_single_actions: bool,
    pub auto_refresh_devices: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            adb_path: String::new(),
            backup_folder: String::new(),
            default_disable: true,
            ask_before_batch: true,
            include_uninstalled: true,
            show_unsafe: true,
            expert_mode: false,
            snapshot_before_batch: true,
            confirm_single_actions: false,
            auto_refresh_devices: true,
        }
    }
}

pub fn settings_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata)
            .join("uad-winui")
            .join("settings.json")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home)
            .join(".config")
            .join("uad-winui")
            .join("settings.json")
    } else {
        PathBuf::from("settings.json")
    }
}

pub fn default_backup_folder() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("uad-winui").join("backups")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home)
            .join(".config")
            .join("uad-winui")
            .join("backups")
    } else {
        PathBuf::from("backups")
    }
}

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, text);
    }
}
