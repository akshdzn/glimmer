pub mod actions;
pub mod desktop;
pub mod icons;
pub mod usage;

use crate::desktop::{AppEntry, default_app_dirs, scan_app_dirs};
use crate::icons::IconIndex;
use crate::usage::LaunchUsage;
use glimmer_core::{Action, ItemIcon, Query, SearchItem, SearchProvider};
use nucleo::pattern::{CaseMatching, Normalization, Pattern};
use nucleo::{Config as NucleoConfig, Matcher, Utf32String};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use tracing::info;

pub struct AppSearchProvider {
    dirs: Vec<PathBuf>,
    apps: Arc<Mutex<Vec<AppEntry>>>,
    usage: Mutex<LaunchUsage>,
    matcher: Mutex<Matcher>,
    indexing: Arc<AtomicBool>,
}

impl Default for AppSearchProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl AppSearchProvider {
    pub fn new() -> Self {
        Self::with_dirs_and_usage(default_app_dirs(), LaunchUsage::load_default())
    }

    pub fn with_dirs_and_usage(dirs: Vec<PathBuf>, usage: LaunchUsage) -> Self {
        Self {
            dirs,
            apps: Arc::new(Mutex::new(Vec::new())),
            usage: Mutex::new(usage),
            matcher: Mutex::new(Matcher::new(NucleoConfig::DEFAULT)),
            indexing: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Record a launch for `app_id` and persist the updated count to disk.
    pub fn record_launch(&self, app_id: &str) -> u64 {
        self.usage.lock().unwrap().record(app_id)
    }

    /// Rescan installed applications on a background thread.
    pub fn refresh(&self) {
        let dirs = self.dirs.clone();
        let apps_ref = Arc::clone(&self.apps);
        let indexing = Arc::clone(&self.indexing);
        indexing.store(true, Ordering::SeqCst);

        thread::Builder::new()
            .name("glimmer-app-indexer".into())
            .spawn(move || {
                let mut found = scan_app_dirs(&dirs);
                let icon_index = IconIndex::build();
                for app in &mut found {
                    app.icon_path =
                        icon_index.resolve(app.icon_name.as_deref(), app.desktop_file.as_deref());
                }
                let count = found.len();
                let with_icons = found.iter().filter(|a| a.icon_path.is_some()).count();
                *apps_ref.lock().unwrap() = found;
                indexing.store(false, Ordering::SeqCst);
                info!("Indexed {count} installed applications ({with_icons} with icons)");
            })
            .expect("failed to spawn app indexer thread");
    }

    /// Synchronous scan helper (useful for tests).
    pub fn refresh_sync(&self) {
        let found = scan_app_dirs(&self.dirs);
        *self.apps.lock().unwrap() = found;
    }
}

fn usage_boost(launch_count: u64) -> u32 {
    if launch_count == 0 {
        return 0;
    }
    // Strongly prioritize previously launched apps while keeping exact order by count.
    // Smooth log boost + small linear tie-breaker ensures higher counts always win.
    let base = 600u32;
    let scaled = ((launch_count as f32).ln_1p() * 350.0) as u32;
    let linear = (launch_count.min(50) as u32).saturating_mul(20);
    base.saturating_add(scaled).saturating_add(linear).min(3000)
}

impl SearchProvider for AppSearchProvider {
    fn id(&self) -> &'static str {
        "apps"
    }

    fn start(&self) {
        self.refresh();
    }

    fn is_indexing(&self) -> bool {
        self.indexing.load(Ordering::SeqCst)
    }

    fn search(&self, query: &Query) -> Vec<SearchItem> {
        let needle = query.trimmed();
        let apps = self.apps.lock().unwrap();
        if apps.is_empty() {
            return Vec::new();
        }

        let usage = self.usage.lock().unwrap();
        let mut matcher = self.matcher.lock().unwrap();

        if needle.is_empty() {
            let mut items: Vec<(u64, SearchItem)> = apps
                .iter()
                .filter_map(|app| {
                    let count = usage.count(&app.id);
                    if count == 0 {
                        return None;
                    }
                    let score = 960u32.saturating_add(usage_boost(count));
                    Some((count, app_to_item(app, score, Vec::new())))
                })
                .collect();
            items.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
            });
            return items
                .into_iter()
                .take(query.limit)
                .map(|(_, item)| item)
                .collect();
        }

        let pattern = Pattern::parse(needle, CaseMatching::Smart, Normalization::Smart);
        let needle_lower = needle.to_lowercase();
        let mut indices = Vec::new();
        let mut results = Vec::new();

        for app in apps.iter() {
            let search_haystack = Utf32String::from(app.search_text());
            let Some(fuzzy_score) = pattern.score(search_haystack.slice(..), &mut matcher) else {
                continue;
            };

            indices.clear();
            let title_haystack = Utf32String::from(app.name.as_str());
            let title_matched = pattern
                .indices(title_haystack.slice(..), &mut matcher, &mut indices)
                .is_some();

            let lower_name = app.name.to_lowercase();
            let name_bonus = if lower_name == needle_lower {
                450
            } else if lower_name.starts_with(&needle_lower) {
                250
            } else if lower_name.contains(&needle_lower) {
                120
            } else if title_matched {
                40
            } else {
                0
            };

            let count = usage.count(&app.id);
            let score = 1000u32
                .saturating_add(fuzzy_score.min(400))
                .saturating_add(name_bonus)
                .saturating_add(usage_boost(count));

            results.push(app_to_item(app, score, indices.clone()));
        }

        results.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        results.truncate(query.limit);
        results
    }
}

fn app_to_item(app: &AppEntry, score: u32, match_indices: Vec<u32>) -> SearchItem {
    let mut actions = vec![Action::LaunchApp {
        id: app.id.clone(),
        desktop_file: app.desktop_file.clone(),
        exec: app.exec.clone(),
        terminal: app.terminal,
    }];
    if let Some(path) = &app.desktop_file {
        actions.push(Action::RevealInFileManager(path.clone()));
        actions.push(Action::CopyToClipboard(path.to_string_lossy().into_owned()));
    }

    SearchItem {
        id: format!("app:{}", app.id),
        provider_id: "apps",
        title: app.name.clone(),
        subtitle: app.subtitle.clone(),
        score,
        match_indices,
        icon: ItemIcon::App {
            icon_name: app.icon_name.clone(),
            icon_path: app.icon_path.clone(),
        },
        actions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn prioritizes_frequently_launched_apps_in_fuzzy_search() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("files.desktop"),
            "[Desktop Entry]\nType=Application\nName=Files\nExec=nautilus\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("firefox.desktop"),
            "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("fonts.desktop"),
            "[Desktop Entry]\nType=Application\nName=Font Viewer\nExec=gnome-font-viewer\n",
        )
        .unwrap();

        let usage = LaunchUsage::load(dir.path().join("usage.toml"));
        let provider = AppSearchProvider::with_dirs_and_usage(vec![dir.path().to_path_buf()], usage);
        provider.refresh_sync();

        // Simulate launching Firefox multiple times and Font Viewer once.
        for _ in 0..5 {
            provider.record_launch("firefox.desktop");
        }
        provider.record_launch("fonts.desktop");

        let hits = provider.search(&Query::new("f", 10));
        let titles: Vec<_> = hits.iter().map(|h| h.title.as_str()).collect();
        assert_eq!(titles, vec!["Firefox", "Font Viewer", "Files"]);

        // Empty query should also surface launched apps sorted by count.
        let empty_hits = provider.search(&Query::new("", 10));
        let empty_titles: Vec<_> = empty_hits.iter().map(|h| h.title.as_str()).collect();
        assert_eq!(empty_titles, vec!["Firefox", "Font Viewer"]);
    }
}
