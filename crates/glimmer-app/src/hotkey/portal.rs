use crate::events::AppEvent;
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use ashpd::{AppID, zvariant};
use futures_util::StreamExt;
use glimmer_core::Hotkey;
use std::collections::HashMap;
use std::fs;
use std::sync::mpsc::Sender;
use std::thread;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{info, warn};

const APP_ID: &str = "io.github.glimmer.Launcher";
const SHORTCUT_ID: &str = "toggle-launcher";

/// Ensure a matching `.desktop` file exists so xdg-desktop-portal-gnome can
/// display the app name and persist GlobalShortcuts permissions.
fn ensure_desktop_file() {
    let Some(data_dir) = dirs::data_dir() else {
        return;
    };
    let apps_dir = data_dir.join("applications");
    let desktop_path = apps_dir.join(format!("{APP_ID}.desktop"));
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "glimmer".to_string());

    let contents = format!(
        "[Desktop Entry]\nType=Application\nName=Glimmer\nComment=Keyboard-first desktop launcher\nExec={exe}\nTerminal=false\nCategories=Utility;\nNoDisplay=true\n"
    );

    if let Ok(existing) = fs::read_to_string(&desktop_path)
        && existing == contents
    {
        return;
    }

    if fs::create_dir_all(&apps_dir).is_ok() {
        let _ = fs::write(&desktop_path, contents);
    }
}

enum PortalCmd {
    Configure,
    Rebind(Option<Hotkey>),
}

pub struct PortalHotkeyBackend {
    cmd_tx: tokio_mpsc::UnboundedSender<PortalCmd>,
}

impl PortalHotkeyBackend {
    pub fn start(initial: Option<Hotkey>, event_tx: Sender<AppEvent>) -> Self {
        let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel::<PortalCmd>();

        thread::Builder::new()
            .name("glimmer-portal-hotkey".into())
            .spawn(move || {
                ensure_desktop_file();

                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("failed to build tokio runtime for portal");

                rt.block_on(async move {
                    if let Ok(app_id) = AppID::try_from(APP_ID) {
                        match ashpd::register_host_app(app_id).await {
                            Ok(()) => info!("Registered host app id '{APP_ID}' with portal"),
                            Err(err) => warn!("register_host_app('{APP_ID}') warning: {err}"),
                        }
                    }

                    let proxy = match GlobalShortcuts::new().await {
                        Ok(p) => p,
                        Err(err) => {
                            warn!("GlobalShortcuts portal unavailable: {err}");
                            let _ = event_tx.send(AppEvent::PortalStatus(
                                "GlobalShortcuts portal unavailable on this session".into(),
                            ));
                            return;
                        }
                    };

                    let session = match proxy.create_session().await {
                        Ok(s) => s,
                        Err(err) => {
                            warn!("Failed to create GlobalShortcuts session: {err}");
                            let _ = event_tx.send(AppEvent::PortalStatus(format!(
                                "Failed to create portal session: {err}"
                            )));
                            return;
                        }
                    };

                    let mut activated = match proxy.receive_activated().await {
                        Ok(s) => s,
                        Err(err) => {
                            warn!("Failed to subscribe to Activated signal: {err}");
                            return;
                        }
                    };

                    let mut changed = proxy.receive_shortcuts_changed().await.ok();

                    let mut active_hotkey = initial;
                    let already_bound = fetch_existing_shortcut(&proxy, &session, &event_tx).await;
                    let is_kde = std::env::var("XDG_CURRENT_DESKTOP")
                        .map(|d| d.to_ascii_uppercase().contains("KDE"))
                        .unwrap_or(false);
                    if !already_bound {
                        if let Some(hk) = active_hotkey.as_ref() {
                            bind_shortcut(&proxy, &session, Some(hk), &event_tx).await;
                        } else {
                            let _ = event_tx.send(AppEvent::PortalStatus(
                                "No launch hotkey configured".into(),
                            ));
                        }
                    } else if is_kde {
                        // xdg-desktop-portal-kde persists shortcuts across sessions so
                        // ListShortcuts succeeds, but it does not deliver Activated signals
                        // until BindShortcuts is called on the new session.
                        bind_shortcut(&proxy, &session, None, &event_tx).await;
                    }

                    loop {
                        tokio::select! {
                            Some(signal) = activated.next() => {
                                if signal.shortcut_id() == SHORTCUT_ID {
                                    let _ = event_tx.send(AppEvent::Toggle);
                                }
                            }
                            Some(cmd) = cmd_rx.recv() => {
                                match cmd {
                                    PortalCmd::Configure => {
                                        configure_shortcuts(&proxy, &session, active_hotkey.as_ref(), &event_tx).await;
                                    }
                                    PortalCmd::Rebind(Some(hk)) => {
                                        active_hotkey = Some(hk.clone());
                                        bind_shortcut(&proxy, &session, Some(&hk), &event_tx).await;
                                    }
                                    PortalCmd::Rebind(None) => {
                                        active_hotkey = None;
                                        let _ = event_tx.send(AppEvent::PortalStatus(
                                            "Hotkey cleared".into(),
                                        ));
                                    }
                                }
                            }
                            Some(chg) = async {
                                match changed.as_mut() {
                                    Some(stream) => stream.next().await,
                                    None => std::future::pending().await,
                                }
                            } => {
                                for shortcut in chg.shortcuts() {
                                    if shortcut.id() == SHORTCUT_ID {
                                        let desc = shortcut.trigger_description().to_string();
                                        info!("Global shortcut updated by OS: {desc}");
                                        let _ = event_tx.send(AppEvent::ShortcutChanged(desc));
                                    }
                                }
                            }
                            else => break,
                        }
                    }
                });
            })
            .expect("failed to spawn portal hotkey thread");

        Self { cmd_tx }
    }

    pub fn update_hotkey(&self, hotkey: Option<Hotkey>) {
        let _ = self.cmd_tx.send(PortalCmd::Rebind(hotkey));
    }

    pub fn set_paused(&self, _paused: bool) {
        // Portal handles shortcuts out-of-process; no local pause needed.
    }

    pub fn open_os_shortcut_config(&self) {
        let _ = self.cmd_tx.send(PortalCmd::Configure);
    }
}

async fn fetch_existing_shortcut(
    proxy: &GlobalShortcuts<'_>,
    session: &ashpd::desktop::Session<'_, GlobalShortcuts<'_>>,
    event_tx: &Sender<AppEvent>,
) -> bool {
    let Ok(req) = proxy.list_shortcuts(session).await else {
        return false;
    };
    let Ok(resp) = req.response() else {
        return false;
    };
    if let Some(s) = resp.shortcuts().iter().find(|s| s.id() == SHORTCUT_ID) {
        let desc = s.trigger_description().to_string();
        info!("Existing global shortcut from portal: '{desc}'");
        if !desc.is_empty() {
            let _ = event_tx.send(AppEvent::ShortcutChanged(desc));
        }
        let _ = event_tx.send(AppEvent::PortalStatus(
            "Active via xdg-desktop-portal".into(),
        ));
        return true;
    }
    false
}

async fn configure_shortcuts(
    proxy: &GlobalShortcuts<'_>,
    session: &ashpd::desktop::Session<'_, GlobalShortcuts<'_>>,
    active_hotkey: Option<&Hotkey>,
    event_tx: &Sender<AppEvent>,
) {
    let options: HashMap<&str, zvariant::Value<'_>> = HashMap::new();
    match proxy
        .call_method("ConfigureShortcuts", &(session, "", options))
        .await
    {
        Ok(_) => {
            info!("Opened GlobalShortcuts ConfigureShortcuts dialog");
            let _ = event_tx.send(AppEvent::PortalStatus(
                "Opened system shortcut dialog".into(),
            ));
        }
        Err(err) => {
            warn!("ConfigureShortcuts failed ({err}); falling back to bind_shortcuts");
            let hk = active_hotkey.cloned().unwrap_or_default();
            bind_shortcut(proxy, session, Some(&hk), event_tx).await;
        }
    }
}

async fn bind_shortcut(
    proxy: &GlobalShortcuts<'_>,
    session: &ashpd::desktop::Session<'_, GlobalShortcuts<'_>>,
    hotkey: Option<&Hotkey>,
    event_tx: &Sender<AppEvent>,
) {
    let trigger = hotkey.map(|hk| hk.to_xdg_trigger());
    let shortcut = NewShortcut::new(SHORTCUT_ID, "Toggle Glimmer launcher")
        .preferred_trigger(trigger.as_deref());

    match proxy.bind_shortcuts(session, &[shortcut], None).await {
        Ok(req) => match req.response() {
            Ok(bound) => {
                if let Some(s) = bound.shortcuts().iter().find(|s| s.id() == SHORTCUT_ID) {
                    let desc = s.trigger_description().to_string();
                    info!("Bound global shortcut via portal: {desc}");
                    let _ = event_tx.send(AppEvent::ShortcutChanged(desc));
                }
                let _ = event_tx.send(AppEvent::PortalStatus(
                    "Active via xdg-desktop-portal".into(),
                ));
            }
            Err(err) => {
                warn!("bind_shortcuts response error: {err}");
                let _ = event_tx.send(AppEvent::PortalStatus(format!(
                    "Portal declined binding ({err}) — use Configure button"
                )));
            }
        },
        Err(err) => {
            warn!("bind_shortcuts failed: {err}");
            let _ = event_tx.send(AppEvent::PortalStatus(format!(
                "Failed to register shortcut: {err}"
            )));
        }
    }
}
