mod assets;
mod calc;
mod commands;
mod events;
mod hotkey;
mod sys;
mod theme;
mod tray;
mod views;
#[cfg(target_os = "windows")]
mod win32;

use crate::assets::GlimmerAssets;
use crate::calc::CalculatorProvider;
use crate::commands::BuiltinCommandProvider;
use crate::events::AppEvent;
use crate::hotkey::HotkeyManager;
use crate::sys::SystemControlProvider;
use crate::theme::Theme;
use crate::views::GlimmerRoot;
use crate::views::root::ActivePane;
use glimmer_apps::AppSearchProvider;
use glimmer_core::{Config, ProviderRegistry};
use glimmer_files::FileSearchProvider;
use gpui::{
    App, AppContext, Bounds, Corners, Entity, QuitMode, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowOptions, px, size,
};
#[cfg(target_os = "windows")]
use gpui::WindowKind;
#[cfg(not(target_os = "windows"))]
use gpui::{TitlebarOptions, WindowDecorations};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use tracing::{info, warn};

struct WindowState {
    handle: Option<WindowHandle<GlimmerRoot>>,
    root: Option<Entity<GlimmerRoot>>,
    os_shortcut_label: Option<String>,
    status_message: Option<String>,
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "glimmer=info,glimmer_apps=info,glimmer_files=info".into()),
        )
        .init();

    let config = Config::load();
    info!("Loaded config from {}", Config::config_path().display());

    let apps_provider = Arc::new(AppSearchProvider::new());
    let files_provider = Arc::new(FileSearchProvider::new(config.clone()));
    let calc_provider = Arc::new(CalculatorProvider::new());
    let sys_provider = Arc::new(SystemControlProvider::new());
    let cmd_provider = Arc::new(BuiltinCommandProvider::new());

    let mut registry = ProviderRegistry::new();
    registry.register(Arc::clone(&cmd_provider));
    registry.register(Arc::clone(&calc_provider));
    registry.register(Arc::clone(&sys_provider));
    registry.register(Arc::clone(&apps_provider));
    registry.register(Arc::clone(&files_provider));
    registry.start_all();
    let registry = Arc::new(registry);

    let (tx, rx) = mpsc::channel::<AppEvent>();
    let _tray = tray::spawn_tray(tx.clone());
    let hotkey_manager = Arc::new(HotkeyManager::start(config.hotkey.clone(), tx.clone()));

    let state = Arc::new(Mutex::new(WindowState {
        handle: None,
        root: None,
        os_shortcut_label: None,
        status_message: None,
    }));

    let start_in_tray = config.start_in_tray;
    let app = gpui_platform::application()
        .with_assets(GlimmerAssets)
        .with_quit_mode(QuitMode::Explicit);

    app.run(move |cx: &mut App| {
        let state_closed = Arc::clone(&state);
        cx.on_window_closed(move |_cx, window_id| {
            let mut st = state_closed.lock().unwrap();
            if st
                .handle
                .as_ref()
                .is_some_and(|h| h.window_id() == window_id)
            {
                st.handle = None;
                st.root = None;
            }
        })
        .detach();

        if !start_in_tray {
            open_or_focus_window(
                ActivePane::Launcher,
                &config,
                &registry,
                &apps_provider,
                &files_provider,
                &calc_provider,
                &hotkey_manager,
                &state,
                cx,
            );
        } else {
            info!(
                "Glimmer started minimized to tray (hotkey backend: {})",
                hotkey_manager.backend_label()
            );
        }

        let state_bg = Arc::clone(&state);
        let config_bg = config.clone();
        let registry_bg = Arc::clone(&registry);
        let apps_bg = Arc::clone(&apps_provider);
        let files_bg = Arc::clone(&files_provider);
        let calc_bg = Arc::clone(&calc_provider);
        let hotkey_bg = Arc::clone(&hotkey_manager);

        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;

                while let Ok(event) = rx.try_recv() {
                    let should_quit = cx.update(|cx| match event {
                        AppEvent::Toggle => {
                            let existing = state_bg.lock().unwrap().handle;
                            if let Some(handle) = existing {
                                let closed = handle.update(cx, |_, window, _| {
                                    window.remove_window();
                                });
                                if closed.is_ok() {
                                    let mut st = state_bg.lock().unwrap();
                                    st.handle = None;
                                    st.root = None;
                                    return false;
                                }
                            }
                            open_or_focus_window(
                                ActivePane::Launcher,
                                &config_bg,
                                &registry_bg,
                                &apps_bg,
                                &files_bg,
                                &calc_bg,
                                &hotkey_bg,
                                &state_bg,
                                cx,
                            );
                            false
                        }
                        AppEvent::ShowLauncher => {
                            open_or_focus_window(
                                ActivePane::Launcher,
                                &config_bg,
                                &registry_bg,
                                &apps_bg,
                                &files_bg,
                                &calc_bg,
                                &hotkey_bg,
                                &state_bg,
                                cx,
                            );
                            false
                        }
                        AppEvent::OpenSettings => {
                            open_or_focus_window(
                                ActivePane::Settings,
                                &config_bg,
                                &registry_bg,
                                &apps_bg,
                                &files_bg,
                                &calc_bg,
                                &hotkey_bg,
                                &state_bg,
                                cx,
                            );
                            false
                        }
                        AppEvent::Hide => {
                            let existing = state_bg.lock().unwrap().handle.take();
                            if let Some(handle) = existing {
                                let _ = handle.update(cx, |_, window, _| {
                                    window.remove_window();
                                });
                            }
                            state_bg.lock().unwrap().root = None;
                            false
                        }
                        AppEvent::ShortcutChanged(label) => {
                            let root_opt = {
                                let mut st = state_bg.lock().unwrap();
                                st.os_shortcut_label = Some(label.clone());
                                st.root.clone()
                            };
                            if let Some(root) = root_opt {
                                root.update(cx, |this, cx| {
                                    this.set_os_shortcut_label(label, cx);
                                });
                            }
                            false
                        }
                        AppEvent::PortalStatus(msg) => {
                            let root_opt = {
                                let mut st = state_bg.lock().unwrap();
                                st.status_message = Some(msg.clone());
                                st.root.clone()
                            };
                            if let Some(root) = root_opt {
                                root.update(cx, |this, cx| {
                                    this.set_status_message(msg, cx);
                                });
                            }
                            false
                        }
                        AppEvent::Quit => {
                            cx.quit();
                            true
                        }
                    });

                    if should_quit {
                        return;
                    }
                }
            }
        })
        .detach();
    });
}

fn open_or_focus_window(
    pane: ActivePane,
    config: &Config,
    registry: &Arc<ProviderRegistry>,
    apps_provider: &Arc<AppSearchProvider>,
    files_provider: &Arc<FileSearchProvider>,
    calc_provider: &Arc<CalculatorProvider>,
    hotkey_manager: &Arc<HotkeyManager>,
    state: &Arc<Mutex<WindowState>>,
    cx: &mut App,
) {
    let existing = state.lock().unwrap().handle;
    if let Some(handle) = existing {
        let updated = handle.update(cx, |root, window, cx| {
            root.set_pane(pane, window, cx);
            window.activate_window();
            #[cfg(target_os = "windows")]
            win32::force_focus(window);
        });
        if updated.is_ok() {
            return;
        }
    }

    let (os_shortcut_label, status_message) = {
        let st = state.lock().unwrap();
        (st.os_shortcut_label.clone(), st.status_message.clone())
    };

    let latest_config = Config::load();
    // Always open at full height so the compositor centers the expanded palette.
    // On Linux/macOS blur mode, GlimmerRoot shrinks the window height to match the card
    // after the initial frame so the top edge stays anchored in the Raycast position.
    let bounds = Bounds::centered(
        None,
        size(px(Theme::WINDOW_WIDTH), px(Theme::WINDOW_HEIGHT)),
        cx,
    );
    #[cfg(target_os = "windows")]
    let backdrop = if latest_config.blur {
        let scale = win32::primary_scale_factor();
        let bx: f32 = bounds.origin.x.into();
        let by: f32 = bounds.origin.y.into();
        let bw: f32 = bounds.size.width.into();
        let bh: f32 = bounds.size.height.into();
        win32::capture_blurred_backdrop(
            (bx * scale).round() as i32,
            (by * scale).round() as i32,
            (bw * scale).round() as i32,
            (bh * scale).round() as i32,
            10,
        )
    } else {
        None
    };
    #[cfg(not(target_os = "windows"))]
    let backdrop: Option<()> = None;
    #[cfg(target_os = "windows")]
    let window_background = WindowBackgroundAppearance::Transparent;
    #[cfg(not(target_os = "windows"))]
    let window_background = if latest_config.blur {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Transparent
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        #[cfg(target_os = "windows")]
        kind: WindowKind::PopUp,
        #[cfg(target_os = "windows")]
        titlebar: None,
        #[cfg(not(target_os = "windows"))]
        titlebar: Some(TitlebarOptions {
            title: Some("Glimmer".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        #[cfg(target_os = "windows")]
        window_decorations: None,
        #[cfg(not(target_os = "windows"))]
        window_decorations: Some(WindowDecorations::Client),
        window_background,
        is_resizable: false,
        focus: true,
        show: true,
        ..Default::default()
    };

    let config_c = latest_config;
    let _ = config;
    let registry_c = Arc::clone(registry);
    let apps_c = Arc::clone(apps_provider);
    let files_c = Arc::clone(files_provider);
    let calc_c = Arc::clone(calc_provider);
    let hotkey_c = Arc::clone(hotkey_manager);
    let state_c = Arc::clone(state);

    let open_task = cx.open_window(options, move |window, cx| {
        window.set_client_corner_radii(Corners::all(px(16.0)));
        let root = cx.new(|cx| {
            GlimmerRoot::new(
                pane,
                config_c,
                registry_c,
                apps_c,
                files_c,
                calc_c,
                hotkey_c,
                os_shortcut_label,
                status_message,
                backdrop,
                cx,
            )
        });
        root.update(cx, |r, cx| r.focus_input(window, cx));
        #[cfg(target_os = "windows")]
        {
            win32::disable_shadow(window, Theme::WINDOW_WIDTH, Theme::WINDOW_HEIGHT);
            win32::force_focus(window);
        }
        root
    });

    cx.spawn(async move |cx| {
        match open_task.await {
            Ok(handle) => {
                let root = handle.entity(cx).ok();
                let mut st = state_c.lock().unwrap();
                st.handle = Some(handle);
                st.root = root;
            }
            Err(err) => {
                warn!("Failed to open Glimmer window: {err}");
            }
        }
    })
    .detach();
}
