pub mod actions;

use glimmer_core::{Action, Config, ItemIcon, Query, SearchItem, SearchProvider};
use ignore::WalkBuilder;
use nucleo::pattern::{CaseMatching, Normalization};
use nucleo::{Config as NucleoConfig, Matcher, Nucleo, Utf32String};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use tracing::info;

#[derive(Clone)]
struct FileEntry {
    path: PathBuf,
    title: String,
    subtitle: String,
    is_dir: bool,
    extension: Option<String>,
}

impl FileEntry {
    fn from_path(path: PathBuf, home: Option<&Path>) -> Self {
        let is_dir = path.is_dir();
        let title = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let parent = path.parent().unwrap_or(&path);
        let subtitle = shorten_home(parent, home);
        let extension = if is_dir {
            None
        } else {
            path.extension().map(|e| e.to_string_lossy().into_owned())
        };
        Self {
            path,
            title,
            subtitle,
            is_dir,
            extension,
        }
    }

    fn match_text(&self) -> String {
        if self.subtitle.is_empty() {
            self.title.clone()
        } else {
            format!("{}/{}", self.subtitle, self.title)
        }
    }
}

pub fn shorten_home(path: &Path, home: Option<&Path>) -> String {
    if let Some(home_dir) = home
        && let Ok(stripped) = path.strip_prefix(home_dir)
    {
        if stripped.as_os_str().is_empty() {
            return "~".to_string();
        }
        return format!("~/{}", stripped.display());
    }
    path.display().to_string()
}

pub struct FileSearchProvider {
    nucleo: Mutex<Nucleo<FileEntry>>,
    matcher: Mutex<Matcher>,
    indexing: Arc<AtomicBool>,
    indexed_count: Arc<AtomicUsize>,
    generation: Arc<AtomicUsize>,
    config: Mutex<Config>,
    home: Option<PathBuf>,
    last_query: Mutex<String>,
}

impl FileSearchProvider {
    pub fn new(config: Config) -> Self {
        let nucleo = Nucleo::new(NucleoConfig::DEFAULT, Arc::new(|| {}), None, 1);
        Self {
            nucleo: Mutex::new(nucleo),
            matcher: Mutex::new(Matcher::new(NucleoConfig::DEFAULT.match_paths())),
            indexing: Arc::new(AtomicBool::new(false)),
            indexed_count: Arc::new(AtomicUsize::new(0)),
            generation: Arc::new(AtomicUsize::new(0)),
            config: Mutex::new(config),
            home: dirs::home_dir(),
            last_query: Mutex::new(String::new()),
        }
    }

    pub fn indexed_count(&self) -> usize {
        self.indexed_count.load(Ordering::Relaxed)
    }

    pub fn reindex(&self, config: Config) {
        {
            let mut guard = self.config.lock().unwrap();
            *guard = config.clone();
        }
        {
            let mut nuc = self.nucleo.lock().unwrap();
            nuc.restart(true);
        }
        *self.last_query.lock().unwrap() = String::new();
        self.spawn_walker(config);
    }

    fn spawn_walker(&self, config: Config) {
        let current_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let gen_ref = Arc::clone(&self.generation);
        let indexing = Arc::clone(&self.indexing);
        let count = Arc::clone(&self.indexed_count);
        let injector = self.nucleo.lock().unwrap().injector();
        let home = self.home.clone();

        indexing.store(true, Ordering::SeqCst);
        count.store(0, Ordering::Relaxed);

        let ignored: HashSet<String> = config.ignored_dirs.into_iter().collect();

        thread::Builder::new()
            .name("glimmer-file-indexer".into())
            .spawn(move || {
                let mut seen = 0usize;
                for root in config.search_roots {
                    if gen_ref.load(Ordering::SeqCst) != current_gen {
                        return;
                    }
                    if !root.exists() {
                        continue;
                    }

                    let mut builder = WalkBuilder::new(&root);
                    builder
                        .hidden(!config.show_hidden)
                        .ignore(true)
                        .git_ignore(true)
                        .git_global(false)
                        .git_exclude(false)
                        .follow_links(false);

                    let ignored_clone = ignored.clone();
                    let root_clone = root.clone();
                    builder.filter_entry(move |entry| {
                        let path = entry.path();
                        if path == root_clone {
                            return true;
                        }
                        if let Some(name) = path.file_name().and_then(|n| n.to_str())
                            && ignored_clone.contains(name)
                        {
                            return false;
                        }
                        if let Ok(rel) = path.strip_prefix(&root_clone) {
                            let rel_str = rel.to_string_lossy();
                            if ignored_clone.contains(rel_str.as_ref()) {
                                return false;
                            }
                        }
                        true
                    });

                    let walker = builder.build();
                    for result in walker {
                        if gen_ref.load(Ordering::SeqCst) != current_gen {
                            return;
                        }
                        let Ok(entry) = result else { continue };
                        if entry.depth() == 0 {
                            continue;
                        }
                        let file_entry =
                            FileEntry::from_path(entry.into_path(), home.as_deref());
                        injector.push(file_entry, |item, cols| {
                            cols[0] = Utf32String::from(item.match_text());
                        });
                        seen += 1;
                        if seen.is_multiple_of(1024) {
                            count.store(seen, Ordering::Relaxed);
                        }
                    }
                }
                count.store(seen, Ordering::Relaxed);
                if gen_ref.load(Ordering::SeqCst) == current_gen {
                    indexing.store(false, Ordering::SeqCst);
                    info!("Indexed {seen} filesystem entries");
                }
            })
            .expect("failed to spawn file indexer thread");
    }
}

impl SearchProvider for FileSearchProvider {
    fn id(&self) -> &'static str {
        "files"
    }

    fn start(&self) {
        let cfg = self.config.lock().unwrap().clone();
        self.spawn_walker(cfg);
    }

    fn is_indexing(&self) -> bool {
        self.indexing.load(Ordering::SeqCst)
    }

    fn search(&self, query: &Query) -> Vec<SearchItem> {
        let needle = query.trimmed();
        let mut nuc = self.nucleo.lock().unwrap();
        {
            let mut last = self.last_query.lock().unwrap();
            if *last != needle {
                nuc.pattern.reparse(
                    0,
                    needle,
                    CaseMatching::Smart,
                    Normalization::Smart,
                    needle.starts_with(last.as_str()) && !last.is_empty(),
                );
                *last = needle.to_string();
            }
        }

        // Tick matcher synchronously with a short budget so interactive typing feels instant.
        nuc.tick(10);

        let snap = nuc.snapshot();
        let total = snap.matched_item_count();
        let take = (query.limit as u32).min(total);
        if take == 0 {
            return Vec::new();
        }

        let mut matcher = self.matcher.lock().unwrap();
        let pattern = snap.pattern().column_pattern(0);
        let mut indices = Vec::new();

        snap.matched_items(..take)
            .enumerate()
            .map(|(rank, item)| {
                let entry = item.data;
                indices.clear();
                let mut title_indices = Vec::new();
                if !needle.is_empty() {
                    let haystack = Utf32String::from(entry.title.as_str());
                    pattern.indices(haystack.slice(..), &mut matcher, &mut indices);
                    title_indices.extend_from_slice(&indices);
                }

                // Slightly prefer exact filename matches and shorter paths over deep nested hits.
                let base_score = if needle.is_empty() {
                    100u32.saturating_sub(rank as u32)
                } else {
                    let lower_title = entry.title.to_lowercase();
                    let lower_needle = needle.to_lowercase();
                    let bonus = if lower_title == lower_needle {
                        500
                    } else if lower_title.starts_with(&lower_needle) {
                        250
                    } else if lower_title.contains(&lower_needle) {
                        120
                    } else {
                        0
                    };
                    (800u32.saturating_sub(rank as u32 * 4)).saturating_add(bonus)
                };

                let path_str = entry.path.to_string_lossy().into_owned();
                SearchItem {
                    id: format!("file:{path_str}"),
                    provider_id: "files",
                    title: entry.title.clone(),
                    subtitle: entry.subtitle.clone(),
                    score: base_score,
                    match_indices: title_indices,
                    icon: ItemIcon::File {
                        is_dir: entry.is_dir,
                        extension: entry.extension.clone(),
                    },
                    actions: vec![
                        Action::OpenPath(entry.path.clone()),
                        Action::RevealInFileManager(entry.path.clone()),
                        Action::CopyToClipboard(path_str),
                    ],
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn indexes_files_and_skips_ignored_dirs() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("alpha_notes.md"), "hello").unwrap();
        fs::write(root.join("beta.rs"), "fn main() {}").unwrap();
        let ignored = root.join("node_modules");
        fs::create_dir_all(&ignored).unwrap();
        fs::write(ignored.join("secret_dep.js"), "ignored").unwrap();

        let cfg = Config {
            search_roots: vec![root.to_path_buf()],
            ignored_dirs: vec!["node_modules".into()],
            show_hidden: false,
            max_results: 20,
            ..Config::default()
        };

        let provider = FileSearchProvider::new(cfg);
        provider.start();

        // Wait for background walker to finish.
        for _ in 0..50 {
            if !provider.is_indexing() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        let hits = provider.search(&Query::new("alpha", 10));
        assert!(hits.iter().any(|h| h.title == "alpha_notes.md"));

        let ignored_hits = provider.search(&Query::new("secret_dep", 10));
        assert!(ignored_hits.is_empty());
    }

    #[test]
    fn shorten_home_formats_tilde() {
        let home = Path::new("/home/alice");
        assert_eq!(shorten_home(Path::new("/home/alice"), Some(home)), "~");
        assert_eq!(
            shorten_home(Path::new("/home/alice/docs/work"), Some(home)),
            "~/docs/work"
        );
        assert_eq!(
            shorten_home(Path::new("/etc/hosts"), Some(home)),
            "/etc/hosts"
        );
    }
}
