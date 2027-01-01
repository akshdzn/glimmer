#[cfg(target_os = "linux")]
mod portal;
#[cfg(not(target_os = "linux"))]
mod rdev_backend;

use crate::events::AppEvent;
use glimmer_core::Hotkey;
use std::sync::mpsc::Sender;

/// Cross-platform global hotkey manager.
///
/// - **Linux:** `xdg-desktop-portal` `GlobalShortcuts` via `ashpd` (desktop-agnostic).
/// - **macOS / Windows:** `rdev::listen` background thread.
pub struct HotkeyManager {
    #[cfg(target_os = "linux")]
    inner: portal::PortalHotkeyBackend,
    #[cfg(not(target_os = "linux"))]
    inner: rdev_backend::RdevHotkeyBackend,
}

impl HotkeyManager {
    pub fn start(initial: Option<Hotkey>, tx: Sender<AppEvent>) -> Self {
        #[cfg(target_os = "linux")]
        let inner = portal::PortalHotkeyBackend::start(initial, tx);
        #[cfg(not(target_os = "linux"))]
        let inner = rdev_backend::RdevHotkeyBackend::start(initial, tx);
        Self { inner }
    }

    pub fn update_hotkey(&self, hotkey: Option<Hotkey>) {
        self.inner.update_hotkey(hotkey);
    }

    pub fn set_paused(&self, paused: bool) {
        self.inner.set_paused(paused);
    }

    /// On Linux, re-opens the desktop's native GlobalShortcuts configuration dialog.
    /// No-op on platforms using `rdev`.
    pub fn open_os_shortcut_config(&self) {
        self.inner.open_os_shortcut_config();
    }

    pub fn backend_label(&self) -> &'static str {
        #[cfg(target_os = "linux")]
        {
            "xdg-desktop-portal (GlobalShortcuts)"
        }
        #[cfg(not(target_os = "linux"))]
        {
            "rdev (Global Listener)"
        }
    }
}
