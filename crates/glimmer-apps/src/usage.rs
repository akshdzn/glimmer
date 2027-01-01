use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::warn;

#[derive(Debug, Default, Serialize, Deserialize)]
struct UsageFile {
    #[serde(default)]
    counts: HashMap<String, u64>,
}

/// Persistent launch-count tracker used to prioritize frequently launched apps.
pub struct LaunchUsage {
    path: PathBuf,
    counts: HashMap<String, u64>,
}

impl LaunchUsage {
    pub fn default_path() -> PathBuf {
        let base = dirs::data_local_dir()
            .or_else(dirs::config_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("glimmer").join("app_usage.toml")
    }

    pub fn load_default() -> Self {
        Self::load(Self::default_path())
    }

    pub fn load(path: PathBuf) -> Self {
        let counts = match fs::read_to_string(&path) {
            Ok(raw) => toml::from_str::<UsageFile>(&raw)
                .map(|f| f.counts)
                .unwrap_or_default(),
            Err(_) => HashMap::new(),
        };
        Self { path, counts }
    }

    pub fn count(&self, app_id: &str) -> u64 {
        self.counts.get(app_id).copied().unwrap_or(0)
    }

    pub fn record(&mut self, app_id: &str) -> u64 {
        let entry = self.counts.entry(app_id.to_string()).or_insert(0);
        *entry = entry.saturating_add(1);
        let new_count = *entry;
        if let Err(err) = self.save() {
            warn!("Failed to persist app launch usage to {}: {err}", self.path.display());
        }
        new_count
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create usage dir {}", parent.display()))?;
        }
        let payload = UsageFile {
            counts: self.counts.clone(),
        };
        let body = toml::to_string_pretty(&payload).context("Failed to serialize app usage")?;
        fs::write(&self.path, body)
            .with_context(|| format!("Failed to write usage file {}", self.path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn records_and_reloads_launch_counts() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("app_usage.toml");

        let mut usage = LaunchUsage::load(file.clone());
        assert_eq!(usage.count("firefox.desktop"), 0);
        assert_eq!(usage.record("firefox.desktop"), 1);
        assert_eq!(usage.record("firefox.desktop"), 2);
        assert_eq!(usage.record("kitty.desktop"), 1);

        let reloaded = LaunchUsage::load(file);
        assert_eq!(reloaded.count("firefox.desktop"), 2);
        assert_eq!(reloaded.count("kitty.desktop"), 1);
        assert_eq!(reloaded.count("unknown.desktop"), 0);
    }
}
