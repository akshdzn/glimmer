use glimmer_core::{Action, ItemIcon, Query, SearchItem, SearchProvider};

struct BuiltinCommand {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    keywords: &'static [&'static str],
    action: Action,
}

/// Built-in Glimmer commands exposed alongside files in the launcher.
pub struct BuiltinCommandProvider {
    commands: Vec<BuiltinCommand>,
}

impl Default for BuiltinCommandProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl BuiltinCommandProvider {
    pub fn new() -> Self {
        Self {
            commands: vec![
                BuiltinCommand {
                    id: "cmd:settings",
                    title: "Settings",
                    subtitle: "Configure Glimmer hotkey, search roots, and preferences",
                    keywords: &["settings", "preferences", "config", "hotkey", "shortcut"],
                    action: Action::OpenSettings,
                },
                BuiltinCommand {
                    id: "cmd:reindex",
                    title: "Reindex Files",
                    subtitle: "Rescan configured search roots",
                    keywords: &["reindex", "refresh", "rescan", "reload", "files"],
                    action: Action::ReindexFiles,
                },
                BuiltinCommand {
                    id: "cmd:quit",
                    title: "Quit Glimmer",
                    subtitle: "Exit the launcher completely",
                    keywords: &["quit", "exit", "close", "stop"],
                    action: Action::QuitApp,
                },
            ],
        }
    }
}

impl SearchProvider for BuiltinCommandProvider {
    fn id(&self) -> &'static str {
        "commands"
    }

    fn search(&self, query: &Query) -> Vec<SearchItem> {
        let needle = query.trimmed().to_lowercase();
        let mut out = Vec::new();

        for (idx, cmd) in self.commands.iter().enumerate() {
            let title_lower = cmd.title.to_lowercase();
            let score = if needle.is_empty() {
                // Keep Settings pinned near the top when the query is empty.
                if idx == 0 { 950 } else { 0 }
            } else if title_lower == needle {
                2000
            } else if title_lower.starts_with(&needle) {
                1800
            } else if cmd.keywords.iter().any(|k| k.starts_with(&needle)) {
                1600
            } else if title_lower.contains(&needle)
                || cmd.keywords.iter().any(|k| k.contains(&needle))
            {
                1400
            } else {
                0
            };

            if score == 0 {
                continue;
            }

            let match_indices = if needle.is_empty() {
                Vec::new()
            } else if let Some(pos) = title_lower.find(&needle) {
                (pos as u32..(pos + needle.len()) as u32).collect()
            } else {
                Vec::new()
            };

            out.push(SearchItem {
                id: cmd.id.to_string(),
                provider_id: "commands",
                title: cmd.title.to_string(),
                subtitle: cmd.subtitle.to_string(),
                score,
                match_indices,
                icon: ItemIcon::Command(cmd.id),
                actions: vec![cmd.action.clone()],
            });
        }

        out
    }
}
