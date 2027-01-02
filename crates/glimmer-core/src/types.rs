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
    App {
        icon_name: Option<String>,
        icon_path: Option<PathBuf>,
    },
}

/// Commands understood by the built-in system controls provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemCommand {
    SetVolume(u8),
    ToggleMute,
    SetBrightness(u8),
    SetWifi(bool),
    ToggleWifi,
    SetBluetooth(bool),
    ToggleBluetooth,
    SetDarkMode(bool),
    ToggleDarkMode,
}

impl SystemCommand {
    pub fn label(self) -> &'static str {
        match self {
            Self::SetVolume(_) => "Set Volume",
            Self::ToggleMute => "Toggle Mute",
            Self::SetBrightness(_) => "Set Brightness",
            Self::SetWifi(true) => "Turn On Wi-Fi",
            Self::SetWifi(false) => "Turn Off Wi-Fi",
            Self::ToggleWifi => "Toggle Wi-Fi",
            Self::SetBluetooth(true) => "Turn On Bluetooth",
            Self::SetBluetooth(false) => "Turn Off Bluetooth",
            Self::ToggleBluetooth => "Toggle Bluetooth",
            Self::SetDarkMode(true) => "Turn On Dark Mode",
            Self::SetDarkMode(false) => "Turn Off Dark Mode",
            Self::ToggleDarkMode => "Toggle Dark Mode",
        }
    }
}

/// Action executed when the user activates a search item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    OpenPath(PathBuf),
    RevealInFileManager(PathBuf),
    LaunchApp {
        id: String,
        desktop_file: Option<PathBuf>,
        exec: String,
        terminal: bool,
    },
    CopyToClipboard(String),
    CopyResult(String),
    SystemControl(SystemCommand),
    OpenSystemControls,
    OpenSettings,
    ReindexFiles,
    QuitApp,
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Self::OpenPath(_) => "Open",
            Self::RevealInFileManager(_) => "Reveal in Folder",
            Self::LaunchApp { .. } => "Launch",
            Self::CopyToClipboard(_) => "Copy Path",
            Self::CopyResult(_) => "Copy Result",
            Self::SystemControl(cmd) => cmd.label(),
            Self::OpenSystemControls => "Open System Controls",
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
