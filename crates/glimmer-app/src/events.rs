/// Events sent from background subsystems (tray icon, global hotkey) into the GPUI event loop.
#[derive(Debug, Clone)]
pub enum AppEvent {
    Toggle,
    ShowLauncher,
    OpenSettings,
    Hide,
    ShortcutChanged(String),
    PortalStatus(String),
    Quit,
}
