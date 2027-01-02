use crate::hotkey::Hotkey;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::System => Self::Dark,
            Self::Light => Self::System,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub hotkey: Option<Hotkey>,
    pub search_roots: Vec<PathBuf>,
    pub ignored_dirs: Vec<String>,
    pub show_hidden: bool,
    pub max_results: usize,
    pub start_in_tray: bool,
    pub blur: bool,
    pub theme: ThemeMode,
    pub apps_enabled: bool,
    pub files_enabled: bool,
    pub calc_enabled: bool,
    pub sys_enabled: bool,
    pub apps_shortcut: String,
    pub files_shortcut: String,
    pub calc_shortcut: String,
    pub sys_shortcut: String,
}

impl Default for Config {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            hotkey: Some(Hotkey::default()), // Super+Shift+Space
            search_roots: vec![home],
            ignored_dirs: vec![
                ".git".into(),
                "node_modules".into(),
                "target".into(),
                ".cache".into(),
                ".local/share/Trash".into(),
            ],
            show_hidden: false,
            max_results: 50,
            start_in_tray: true,
            blur: false,
            theme: ThemeMode::System,
            apps_enabled: true,
            files_enabled: true,
            calc_enabled: true,
            sys_enabled: true,
            apps_shortcut: "app".into(),
            files_shortcut: "file".into(),
            calc_shortcut: "calc".into(),
            sys_shortcut: "sys".into(),
        }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("glimmer").join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match fs::read_to_string(&path) {
            Ok(raw) => toml::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create config dir {}", parent.display()))?;
        }
        let body = toml::to_string_pretty(self).context("Failed to serialize config")?;
        fs::write(&path, body)
            .with_context(|| format!("Failed to write config file {}", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrips_toml() {
        let cfg = Config::default();
        let encoded = toml::to_string_pretty(&cfg).unwrap();
        let decoded: Config = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.hotkey, Some(Hotkey::super_shift_space()));
        assert_eq!(decoded.max_results, 50);
        assert!(decoded.start_in_tray);
        assert!(!decoded.show_hidden);
        assert!(!decoded.blur);
        assert_eq!(decoded.theme, ThemeMode::System);
        assert!(decoded.apps_enabled);
        assert!(decoded.files_enabled);
        assert!(decoded.calc_enabled);
        assert!(decoded.sys_enabled);
        assert_eq!(decoded.apps_shortcut, "app");
        assert_eq!(decoded.files_shortcut, "file");
        assert_eq!(decoded.calc_shortcut, "calc");
        assert_eq!(decoded.sys_shortcut, "sys");
    }
}
