use std::path::PathBuf;

/// A search query dispatched to every registered provider.
#[derive(Debug, Clone)]
pub struct Query {
    pub raw: String,
    pub limit: usize,
}

impl Query {
    pub fn new(raw: impl Into<String>, limit: usize) -> Self {
        Self {
            raw: raw.into(),
            limit,
        }
    }

    pub fn trimmed(&self) -> &str {
        self.raw.trim()
    }
}

/// Icon hint rendered by the frontend for a result item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemIcon {
    File {
        is_dir: bool,
        extension: Option<String>,
    },
    Command(&'static str),
}

/// Action executed when the user activates a search item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    OpenPath(PathBuf),
    RevealInFileManager(PathBuf),
    CopyToClipboard(String),
    OpenSettings,
    ReindexFiles,
    QuitApp,
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Self::OpenPath(_) => "Open",
            Self::RevealInFileManager(_) => "Reveal in Folder",
            Self::CopyToClipboard(_) => "Copy Path",
            Self::OpenSettings => "Open Settings",
            Self::ReindexFiles => "Reindex Files",
            Self::QuitApp => "Quit Glimmer",
        }
    }
}

/// A single ranked item returned by a `SearchProvider`.
#[derive(Debug, Clone)]
pub struct SearchItem {
    pub id: String,
    pub provider_id: &'static str,
    pub title: String,
    pub subtitle: String,
    pub score: u32,
    pub match_indices: Vec<u32>,
    pub icon: ItemIcon,
    pub actions: Vec<Action>,
}

impl SearchItem {
    pub fn primary_action(&self) -> Option<&Action> {
        self.actions.first()
    }
}
