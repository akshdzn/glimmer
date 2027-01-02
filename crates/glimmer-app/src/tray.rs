use crate::events::AppEvent;
use std::sync::mpsc::Sender;

/// Handle that keeps the system tray icon alive on the main thread on macOS/Windows.
pub struct TrayHandle {
    #[cfg(not(target_os = "linux"))]
    _tray: Option<tray_icon::TrayIcon>,
}

/// Spawn the system tray icon using pure-Rust `ksni` (StatusNotifierItem over D-Bus) on Linux,
/// and `tray-icon` on macOS/Windows.
pub fn spawn_tray(tx: Sender<AppEvent>) -> TrayHandle {
    #[cfg(target_os = "linux")]
    {
        spawn_ksni_tray(tx);
        TrayHandle {}
    }

    #[cfg(not(target_os = "linux"))]
    {
        spawn_native_tray(tx)
    }
}

#[cfg(target_os = "linux")]
fn spawn_ksni_tray(tx: Sender<AppEvent>) {
    use ksni::menu::{MenuItem, StandardItem};
    use ksni::{Icon, Tray, TrayMethods};
    use tracing::warn;

    struct GlimmerTray {
        tx: Sender<AppEvent>,
    }

    impl Tray for GlimmerTray {
        fn id(&self) -> String {
            "glimmer-launcher".into()
        }

        fn title(&self) -> String {
            "Glimmer".into()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            // 16x16 crisp rounded diamond glyph in ARGB32 (Glimmer mark).
            let size = 16i32;
            let mut data = Vec::with_capacity((size * size * 4) as usize);
            let center = 7.5f32;
            for y in 0..size {
                for x in 0..size {
                    let dx = (x as f32 - center).abs();
                    let dy = (y as f32 - center).abs();
                    let dist = dx + dy;
                    if dist <= 6.2 {
                        // Accent indigo-blue (#7c8cff)
                        data.extend_from_slice(&[0xff, 0x7c, 0x8c, 0xff]);
                    } else {
                        data.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
                    }
                }
            }
            vec![Icon {
                width: size,
                height: size,
                data,
            }]
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.tx.send(AppEvent::Toggle);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem {
                    label: "Show Glimmer".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(AppEvent::ShowLauncher);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: "Settings...".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(AppEvent::OpenSettings);
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: "Quit".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(AppEvent::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    std::thread::Builder::new()
        .name("glimmer-tray".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("failed to build tokio runtime for tray");
            rt.block_on(async move {
                let tray = GlimmerTray { tx };
                match tray.spawn().await {
                    Ok(_handle) => {
                        std::future::pending::<()>().await;
                    }
                    Err(err) => {
                        warn!("Could not register SNI tray icon: {err}");
                    }
                }
            });
        })
        .expect("failed to spawn tray thread");
}

#[cfg(not(target_os = "linux"))]
fn spawn_native_tray(tx: Sender<AppEvent>) -> TrayHandle {
    use tracing::warn;
    use tray_icon::TrayIconBuilder;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};

    let menu = Menu::new();
    let show_item = MenuItem::new("Show Glimmer", true, None);
    let settings_item = MenuItem::new("Settings...", true, None);
    let quit_item = MenuItem::new("Quit", true, None);

    let show_id = show_item.id().clone();
    let settings_id = settings_item.id().clone();
    let quit_id = quit_item.id().clone();

    let _ = menu.append(&show_item);
    let _ = menu.append(&settings_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);

    // Keep tray handle on the main thread; `TrayIcon` is `!Send` on Windows/macOS.
    let tray = match TrayIconBuilder::new()
        .with_tooltip("Glimmer")
        .with_menu(Box::new(menu))
        .build()
    {
        Ok(tray) => Some(tray),
        Err(err) => {
            warn!("Could not register tray icon: {err}");
            None
        }
    };

    std::thread::Builder::new()
        .name("glimmer-tray-events".into())
        .spawn(move || {
            while let Ok(event) = MenuEvent::receiver().recv() {
                if event.id == show_id {
                    let _ = tx.send(AppEvent::ShowLauncher);
                } else if event.id == settings_id {
                    let _ = tx.send(AppEvent::OpenSettings);
                } else if event.id == quit_id {
                    let _ = tx.send(AppEvent::Quit);
                    break;
                }
            }
        })
        .expect("failed to spawn tray events thread");

    TrayHandle { _tray: tray }
}
