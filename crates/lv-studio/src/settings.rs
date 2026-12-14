//! Persisted editor preferences (`~/.config/lv-studio/settings.json`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    /// None follows the system (or light if the system does not report a preference).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark_ui: Option<bool>,
    pub recent: Vec<String>,
    pub mcp_enabled: bool,
    pub mcp_port: u16,
    pub snap: u32,
    pub show_grid: bool,
    pub show_rulers: bool,
    pub show_bounds: bool,
    pub bottom_open: bool,
    pub left_width: f32,
    pub right_width: f32,
    pub autosave_secs: u32,
    /// Parent folder of the last starter project (ESP-IDF / Arduino) that was created.
    pub last_starter_dir: String,
    /// What the user chose to export the last time they were asked (`c`, `micropython`, `circuitpython`, `esphome`):
    /// the answer offered next time, and what new projects start with. Empty until they have chosen.
    pub export_language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dark_ui: None,
            recent: vec![],
            mcp_enabled: true,
            mcp_port: 7421,
            snap: 1,
            show_grid: false,
            show_rulers: true,
            show_bounds: false,
            bottom_open: false,
            left_width: 270.0,
            right_width: 330.0,
            autosave_secs: 60,
            last_starter_dir: String::new(),
            export_language: String::new(),
        }
    }
}

/// Where a new starter project's parent folder starts (the browser build keeps it in a virtual folder).
pub fn documents_dir() -> PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    return dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default();
    #[cfg(target_arch = "wasm32")]
    PathBuf::from("/starter")
}

/// Key of the browser's local storage that holds the unsaved-work snapshot.
#[cfg(target_arch = "wasm32")]
pub const RECOVERY_KEY: &str = "lv-studio-recovery";
#[cfg(target_arch = "wasm32")]
const SETTINGS_KEY: &str = "lv-studio-settings";

#[cfg(not(target_arch = "wasm32"))]
fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("lv-studio").join("settings.json"))
}

impl Settings {
    pub fn prefers_dark(&self, system_dark: bool) -> bool {
        self.dark_ui.unwrap_or(system_dark)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load() -> Settings {
        path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    #[cfg(target_arch = "wasm32")]
    pub fn load() -> Settings {
        crate::web::local_get(SETTINGS_KEY).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self) {
        if let Some(p) = path() {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, serde_json::to_string_pretty(self).unwrap_or_default());
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn save(&self) {
        crate::web::local_set(SETTINGS_KEY, &serde_json::to_string(self).unwrap_or_default());
    }

    /// Remember a project file in the "recent" list (the browser build has no files to come back to).
    pub fn add_recent(&mut self, p: &std::path::Path) {
        if cfg!(target_arch = "wasm32") {
            return;
        }
        let s = p.to_string_lossy().to_string();
        self.recent.retain(|r| *r != s);
        self.recent.insert(0, s);
        self.recent.truncate(10);
        self.save();
    }
}

/// Where unsaved work is kept so it survives a crash.
#[cfg(not(target_arch = "wasm32"))]
pub fn recovery_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("lv-studio").join("recovery.lvstudio"))
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn interface_theme_follows_system_by_default() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(!settings.prefers_dark(false));
        assert!(settings.prefers_dark(true));
    }

    #[test]
    fn interface_theme_retains_existing_overrides() {
        for dark in [false, true] {
            let settings: Settings = serde_json::from_value(serde_json::json!({"dark_ui": dark})).unwrap();
            assert_eq!(settings.prefers_dark(!dark), dark);
            assert_eq!(serde_json::to_value(settings).unwrap()["dark_ui"], serde_json::json!(dark));
        }
    }
}
