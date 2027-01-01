use crate::assets::GlimmerAssets;
use crate::hotkey::HotkeyManager;
use crate::theme::{Palette, Theme, lerp_rgb_to_rgba, lerp_rgba};
use glimmer_apps::AppSearchProvider;
use glimmer_apps::actions::launch_app;
use glimmer_core::{
    Action, Config, Hotkey, HotkeyCode, ItemIcon, ProviderRegistry, Query, SearchItem,
    SearchProvider,
};
use glimmer_files::FileSearchProvider;
use glimmer_files::actions::{open_path, reveal_in_file_manager};
use gpui::{
    App, BoxShadow, ClipboardItem, Context, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, PathBuilder, Render, ScrollHandle, ScrollStrategy,
    SharedString, StatefulInteractiveElement, Styled, UniformListScrollHandle, Window,
    WindowBackgroundAppearance, canvas, div, img, linear_color_stop, linear_gradient, point, px,
    rgb, rgba, size, svg, uniform_list,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tracing::{info, warn};

const LAUNCHER_ROW_HEIGHT: f32 = 36.0;
const SETTINGS_ROW_HEIGHT: f32 = 44.0;
const SETTINGS_ROW_GAP: f32 = 3.0;
const SETTINGS_PAD_TOP: f32 = 6.0;
const ACTIONS_MENU_ROW_HEIGHT: f32 = 30.0;
const ACTIONS_MENU_ROW_GAP: f32 = 2.0;
const ACTIONS_MENU_PAD: f32 = 5.0;

fn settings_row_top(ix: usize) -> f32 {
    SETTINGS_PAD_TOP + ix as f32 * (SETTINGS_ROW_HEIGHT + SETTINGS_ROW_GAP)
}

fn actions_menu_row_top(ix: usize) -> f32 {
    ACTIONS_MENU_PAD + ix as f32 * (ACTIONS_MENU_ROW_HEIGHT + ACTIONS_MENU_ROW_GAP)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePane {
    Launcher,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsRow {
    Hotkey,
    ConfigureOsShortcut,
    SearchRoots,
    ShowHidden,
    MaxResults,
    StartInTray,
    Blur,
    Theme,
    Back,
}

impl SettingsRow {
    fn all() -> &'static [Self] {
        #[cfg(target_os = "linux")]
        {
            &[
                Self::Hotkey,
                Self::ConfigureOsShortcut,
                Self::SearchRoots,
                Self::ShowHidden,
                Self::MaxResults,
                Self::StartInTray,
                Self::Blur,
                Self::Theme,
                Self::Back,
            ]
        }
        #[cfg(not(target_os = "linux"))]
        {
            &[
                Self::Hotkey,
                Self::SearchRoots,
                Self::ShowHidden,
                Self::MaxResults,
                Self::StartInTray,
                Self::Blur,
                Self::Theme,
                Self::Back,
            ]
        }
    }
}

pub struct GlimmerRoot {
    pane: ActivePane,
    focus_handle: FocusHandle,

    // Core services
    config: Config,
    registry: Arc<ProviderRegistry>,
    apps_provider: Arc<AppSearchProvider>,
    files_provider: Arc<FileSearchProvider>,
    hotkey_manager: Arc<HotkeyManager>,

    // Launcher state
    query: String,
    results: Vec<SearchItem>,
    selected_index: usize,
    launcher_scroll: UniformListScrollHandle,
    highlight_y: f32,
    highlight_anim_gen: usize,
    actions_menu_open: bool,
    actions_menu_index: usize,
    actions_menu_highlight_y: f32,
    actions_menu_highlight_anim_gen: usize,

    // Window height animation
    window_height: f32,
    resize_anim_gen: usize,
    blur_frames_rendered: u8,
    blur_t: f32,
    blur_anim_gen: usize,
    blur_appearance_active: bool,

    // Settings state
    settings_index: usize,
    settings_scroll: ScrollHandle,
    settings_highlight_y: f32,
    settings_highlight_anim_gen: usize,
    recording_hotkey: bool,
    adding_root: bool,
    new_root_input: String,
    os_shortcut_label: Option<String>,
    status_message: Option<String>,
}

impl GlimmerRoot {
    pub fn new(
        initial_pane: ActivePane,
        config: Config,
        registry: Arc<ProviderRegistry>,
        apps_provider: Arc<AppSearchProvider>,
        files_provider: Arc<FileSearchProvider>,
        hotkey_manager: Arc<HotkeyManager>,
        os_shortcut_label: Option<String>,
        status_message: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let initial_blur = config.blur;
        let mut this = Self {
            pane: initial_pane,
            focus_handle,
            config,
            registry,
            apps_provider,
            files_provider,
            hotkey_manager,
            query: String::new(),
            results: Vec::new(),
            selected_index: 0,
            launcher_scroll: UniformListScrollHandle::new(),
            highlight_y: 0.0,
            highlight_anim_gen: 0,
            actions_menu_open: false,
            actions_menu_index: 0,
            actions_menu_highlight_y: ACTIONS_MENU_PAD,
            actions_menu_highlight_anim_gen: 0,
            // Window height animation
            window_height: if initial_pane == ActivePane::Launcher {
                Theme::SEARCH_BAR_HEIGHT
            } else {
                Theme::WINDOW_HEIGHT
            },
            resize_anim_gen: 0,
            blur_frames_rendered: 0,
            blur_t: if initial_blur { 1.0 } else { 0.0 },
            blur_anim_gen: 0,
            blur_appearance_active: initial_blur,

            // Settings state
            settings_index: 0,
            settings_scroll: ScrollHandle::new(),
            settings_highlight_y: SETTINGS_PAD_TOP,
            settings_highlight_anim_gen: 0,
            recording_hotkey: false,
            adding_root: false,
            new_root_input: String::new(),
            os_shortcut_label,
            status_message,
        };
        this.refresh_results();
        this
    }

    pub fn set_pane(&mut self, pane: ActivePane, window: &mut Window, cx: &mut Context<Self>) {
        self.pane = pane;
        self.recording_hotkey = false;
        self.adding_root = false;
        self.actions_menu_open = false;
        self.actions_menu_index = 0;
        self.hotkey_manager.set_paused(false);
        if pane == ActivePane::Launcher {
            self.refresh_results();
            self.highlight_y = self.selected_index as f32 * LAUNCHER_ROW_HEIGHT;
            self.highlight_anim_gen += 1;
        } else {
            self.settings_highlight_y = settings_row_top(self.settings_index);
            self.settings_highlight_anim_gen += 1;
        }
        self.animate_window_height(window, cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn set_os_shortcut_label(&mut self, label: String, cx: &mut Context<Self>) {
        self.os_shortcut_label = Some(label);
        cx.notify();
    }

    pub fn set_status_message(&mut self, msg: String, cx: &mut Context<Self>) {
        self.status_message = Some(msg);
        cx.notify();
    }

    pub fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    fn animate_launcher_highlight(&mut self, cx: &mut Context<Self>) {
        let target_y = self.selected_index as f32 * LAUNCHER_ROW_HEIGHT;
        if (target_y - self.highlight_y).abs() < 0.35 {
            self.highlight_y = target_y;
            self.highlight_anim_gen += 1;
            return;
        }

        self.highlight_anim_gen = self.highlight_anim_gen.wrapping_add(1);
        let my_gen = self.highlight_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;

                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.highlight_anim_gen != my_gen {
                            return false;
                        }
                        let target = root.selected_index as f32 * LAUNCHER_ROW_HEIGHT;
                        let diff = target - root.highlight_y;
                        if diff.abs() < 0.35 {
                            root.highlight_y = target;
                            cx.notify();
                            return false;
                        }
                        root.highlight_y += diff * 0.28;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);

                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn target_window_height(&self) -> f32 {
        match self.pane {
            ActivePane::Settings => Theme::WINDOW_HEIGHT,
            ActivePane::Launcher => {
                if self.query.trim().is_empty() {
                    Theme::SEARCH_BAR_HEIGHT
                } else if self.results.is_empty() {
                    Theme::SEARCH_BAR_HEIGHT + 22.0 + 56.0 + 42.0
                } else {
                    let visible_rows = self.results.len().min(8) as f32;
                    (Theme::SEARCH_BAR_HEIGHT
                        + 22.0
                        + visible_rows * LAUNCHER_ROW_HEIGHT
                        + 8.0
                        + 42.0)
                        .min(Theme::WINDOW_HEIGHT)
                }
            }
        }
    }

    fn animate_window_height(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let target = self.target_window_height();
        if (target - self.window_height).abs() < 0.75 {
            self.window_height = target;
            self.resize_anim_gen = self.resize_anim_gen.wrapping_add(1);
            return;
        }

        self.resize_anim_gen = self.resize_anim_gen.wrapping_add(1);
        let my_gen = self.resize_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;

                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.resize_anim_gen != my_gen {
                            return false;
                        }
                        let target = root.target_window_height();
                        let diff = target - root.window_height;
                        if diff.abs() < 0.75 {
                            root.window_height = target;
                            cx.notify();
                            return false;
                        }
                        root.window_height += diff * 0.24;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);

                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn animate_blur(&mut self, cx: &mut Context<Self>) {
        let target = if self.config.blur { 1.0 } else { 0.0 };
        if (target - self.blur_t).abs() < 0.005 {
            self.blur_t = target;
            self.blur_anim_gen = self.blur_anim_gen.wrapping_add(1);
            cx.notify();
            return;
        }

        self.blur_anim_gen = self.blur_anim_gen.wrapping_add(1);
        let my_gen = self.blur_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;

                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.blur_anim_gen != my_gen {
                            return false;
                        }
                        let target = if root.config.blur { 1.0 } else { 0.0 };
                        let diff = target - root.blur_t;
                        if diff.abs() < 0.005 {
                            root.blur_t = target;
                            cx.notify();
                            return false;
                        }
                        root.blur_t += diff * 0.22;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);

                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn snap_launcher_highlight(&mut self) {
        self.highlight_y = self.selected_index as f32 * LAUNCHER_ROW_HEIGHT;
        self.highlight_anim_gen = self.highlight_anim_gen.wrapping_add(1);
    }

    fn snap_actions_menu_highlight(&mut self) {
        self.actions_menu_highlight_y = actions_menu_row_top(self.actions_menu_index);
        self.actions_menu_highlight_anim_gen =
            self.actions_menu_highlight_anim_gen.wrapping_add(1);
    }

    fn animate_actions_menu_highlight(&mut self, cx: &mut Context<Self>) {
        let target_y = actions_menu_row_top(self.actions_menu_index);
        if (target_y - self.actions_menu_highlight_y).abs() < 0.35 {
            self.actions_menu_highlight_y = target_y;
            self.actions_menu_highlight_anim_gen =
                self.actions_menu_highlight_anim_gen.wrapping_add(1);
            return;
        }

        self.actions_menu_highlight_anim_gen =
            self.actions_menu_highlight_anim_gen.wrapping_add(1);
        let my_gen = self.actions_menu_highlight_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;

                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.actions_menu_highlight_anim_gen != my_gen {
                            return false;
                        }
                        let target = actions_menu_row_top(root.actions_menu_index);
                        let diff = target - root.actions_menu_highlight_y;
                        if diff.abs() < 0.35 {
                            root.actions_menu_highlight_y = target;
                            cx.notify();
                            return false;
                        }
                        root.actions_menu_highlight_y += diff * 0.28;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);

                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn animate_settings_highlight(&mut self, cx: &mut Context<Self>) {
        let target_y = settings_row_top(self.settings_index);
        if (target_y - self.settings_highlight_y).abs() < 0.35 {
            self.settings_highlight_y = target_y;
            self.settings_highlight_anim_gen = self.settings_highlight_anim_gen.wrapping_add(1);
            return;
        }

        self.settings_highlight_anim_gen = self.settings_highlight_anim_gen.wrapping_add(1);
        let my_gen = self.settings_highlight_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;

                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.settings_highlight_anim_gen != my_gen {
                            return false;
                        }
                        let target = settings_row_top(root.settings_index);
                        let diff = target - root.settings_highlight_y;
                        if diff.abs() < 0.35 {
                            root.settings_highlight_y = target;
                            cx.notify();
                            return false;
                        }
                        root.settings_highlight_y += diff * 0.28;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);

                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn refresh_results(&mut self) {
        let q = Query::new(self.query.clone(), self.config.max_results);
        self.results = self.registry.search(&q);
        if self.results.is_empty() {
            self.selected_index = 0;
        } else if self.selected_index >= self.results.len() {
            self.selected_index = self.results.len() - 1;
        }
    }

    fn save_config(&mut self) {
        if let Err(err) = self.config.save() {
            warn!("Failed to save config: {err}");
            self.status_message = Some(format!("Failed to save config: {err}"));
        }
    }

    fn trigger_reindex(&mut self) {
        self.apps_provider.refresh();
        self.files_provider.reindex(self.config.clone());
        self.status_message = Some("Reindexing apps and files...".into());
    }

    fn execute_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::OpenPath(path) => {
                if let Err(err) = open_path(&path) {
                    warn!("Failed to open {}: {err}", path.display());
                    self.status_message = Some(format!("Could not open file: {err}"));
                } else {
                    window.remove_window();
                }
            }
            Action::RevealInFileManager(path) => {
                if let Err(err) = reveal_in_file_manager(&path) {
                    warn!("Failed to reveal {}: {err}", path.display());
                    self.status_message = Some(format!("Could not reveal file: {err}"));
                } else {
                    window.remove_window();
                }
            }
            Action::LaunchApp {
                id,
                desktop_file,
                exec,
                terminal,
            } => {
                if let Err(err) = launch_app(desktop_file.as_deref(), &exec, terminal) {
                    warn!("Failed to launch app {id}: {err}");
                    self.status_message = Some(format!("Could not launch app: {err}"));
                } else {
                    let count = self.apps_provider.record_launch(&id);
                    info!("Launched app {id} (count: {count})");
                    window.remove_window();
                }
            }
            Action::CopyToClipboard(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status_message = Some("Copied path to clipboard".into());
                cx.notify();
            }
            Action::OpenSettings => {
                self.set_pane(ActivePane::Settings, window, cx);
            }
            Action::ReindexFiles => {
                self.trigger_reindex();
                self.refresh_results();
                cx.notify();
            }
            Action::QuitApp => {
                info!("Quitting Glimmer");
                cx.quit();
            }
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        match self.pane {
            ActivePane::Launcher => self.handle_launcher_key(key, mods, event, window, cx),
            ActivePane::Settings => self.handle_settings_key(key, mods, event, window, cx),
        }
    }

    fn handle_launcher_key(
        &mut self,
        key: &str,
        mods: &gpui::Modifiers,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mods.control && key == "," {
            self.set_pane(ActivePane::Settings, window, cx);
            return;
        }

        if mods.control && key == "k" {
            let has_actions = self
                .results
                .get(self.selected_index)
                .is_some_and(|i| !i.actions.is_empty());
            if self.actions_menu_open {
                self.actions_menu_open = false;
                self.actions_menu_index = 0;
            } else if has_actions {
                self.actions_menu_open = true;
                self.actions_menu_index = 0;
                self.snap_actions_menu_highlight();
            }
            cx.notify();
            return;
        }

        if self.actions_menu_open {
            let action_count = self
                .results
                .get(self.selected_index)
                .map_or(0, |i| i.actions.len());
            if action_count == 0 {
                self.actions_menu_open = false;
                self.actions_menu_index = 0;
            } else {
                match key {
                    "escape" => {
                        self.actions_menu_open = false;
                        self.actions_menu_index = 0;
                        cx.notify();
                        return;
                    }
                    "up" => {
                        self.actions_menu_index = if self.actions_menu_index == 0 {
                            action_count - 1
                        } else {
                            self.actions_menu_index - 1
                        };
                        self.animate_actions_menu_highlight(cx);
                        cx.notify();
                        return;
                    }
                    "down" | "tab" => {
                        self.actions_menu_index = (self.actions_menu_index + 1) % action_count;
                        self.animate_actions_menu_highlight(cx);
                        cx.notify();
                        return;
                    }
                    "enter" => {
                        let action = self
                            .results
                            .get(self.selected_index)
                            .and_then(|i| i.actions.get(self.actions_menu_index))
                            .cloned();
                        self.actions_menu_open = false;
                        self.actions_menu_index = 0;
                        if let Some(act) = action {
                            self.execute_action(act, window, cx);
                        }
                        cx.notify();
                        return;
                    }
                    _ => {
                        self.actions_menu_open = false;
                        self.actions_menu_index = 0;
                    }
                }
            }
        }

        match key {
            "escape" => {
                window.remove_window();
            }
            "up" => {
                if !self.results.is_empty() {
                    if self.selected_index == 0 {
                        self.selected_index = self.results.len() - 1;
                    } else {
                        self.selected_index -= 1;
                    }
                    self.launcher_scroll
                        .scroll_to_item(self.selected_index, ScrollStrategy::Nearest);
                    self.animate_launcher_highlight(cx);
                    cx.notify();
                }
            }
            "down" => {
                if !self.results.is_empty() {
                    self.selected_index = (self.selected_index + 1) % self.results.len();
                    self.launcher_scroll
                        .scroll_to_item(self.selected_index, ScrollStrategy::Nearest);
                    self.animate_launcher_highlight(cx);
                    cx.notify();
                }
            }
            "enter" => {
                if let Some(item) = self.results.get(self.selected_index).cloned() {
                    let action = if mods.control {
                        item.actions
                            .iter()
                            .find(|a| matches!(a, Action::RevealInFileManager(_)))
                            .cloned()
                            .or_else(|| item.primary_action().cloned())
                    } else {
                        item.primary_action().cloned()
                    };
                    if let Some(act) = action {
                        self.execute_action(act, window, cx);
                    }
                }
            }
            "y" if mods.control => {
                if let Some(item) = self.results.get(self.selected_index).cloned()
                    && let Some(act) = item
                        .actions
                        .iter()
                        .find(|a| matches!(a, Action::CopyToClipboard(_)))
                        .cloned()
                {
                    self.execute_action(act, window, cx);
                }
            }
            "backspace" => {
                if mods.control {
                    self.query.clear();
                } else {
                    self.query.pop();
                }
                self.selected_index = 0;
                self.snap_launcher_highlight();
                self.refresh_results();
                self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                self.animate_window_height(window, cx);
                cx.notify();
            }
            _ => {
                if !mods.control && !mods.alt && !mods.platform {
                    if let Some(ch) = event.keystroke.key_char.as_deref() {
                        if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                            self.query.push_str(ch);
                            self.selected_index = 0;
                            self.snap_launcher_highlight();
                            self.refresh_results();
                            self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                            self.animate_window_height(window, cx);
                            cx.notify();
                        }
                    } else if key.len() == 1 {
                        self.query.push_str(key);
                        self.selected_index = 0;
                        self.snap_launcher_highlight();
                        self.refresh_results();
                        self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                        self.animate_window_height(window, cx);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn handle_settings_key(
        &mut self,
        key: &str,
        mods: &gpui::Modifiers,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.recording_hotkey {
            if key == "escape" {
                self.recording_hotkey = false;
                self.hotkey_manager.set_paused(false);
                self.status_message = Some("Hotkey recording cancelled".into());
                cx.notify();
                return;
            }
            if key == "backspace" {
                self.config.hotkey = None;
                self.recording_hotkey = false;
                self.hotkey_manager.set_paused(false);
                self.hotkey_manager.update_hotkey(None);
                self.save_config();
                self.status_message = Some("Launch hotkey cleared".into());
                cx.notify();
                return;
            }
            if let Ok(code) = HotkeyCode::parse(key) {
                let hk = Hotkey {
                    ctrl: mods.control,
                    alt: mods.alt,
                    shift: mods.shift,
                    meta: mods.platform,
                    key: code,
                };
                if !hk.has_modifier() {
                    self.status_message =
                        Some("Include at least one modifier (Super, Ctrl, Alt, Shift)".into());
                    cx.notify();
                    return;
                }
                self.config.hotkey = Some(hk.clone());
                self.recording_hotkey = false;
                self.hotkey_manager.set_paused(false);
                self.hotkey_manager.update_hotkey(Some(hk.clone()));
                self.save_config();
                self.status_message = Some(format!("Saved hotkey: {}", hk.display()));
                cx.notify();
            }
            return;
        }

        if self.adding_root {
            match key {
                "escape" => {
                    self.adding_root = false;
                    self.new_root_input.clear();
                    cx.notify();
                }
                "enter" => {
                    let trimmed = self.new_root_input.trim();
                    if !trimmed.is_empty() {
                        let path = expand_tilde(trimmed);
                        if path.exists() && path.is_dir() {
                            if !self.config.search_roots.contains(&path) {
                                self.config.search_roots.push(path);
                                self.save_config();
                                self.trigger_reindex();
                            }
                            self.adding_root = false;
                            self.new_root_input.clear();
                        } else {
                            self.status_message =
                                Some(format!("Directory does not exist: {}", path.display()));
                        }
                    } else {
                        self.adding_root = false;
                    }
                    cx.notify();
                }
                "backspace" => {
                    self.new_root_input.pop();
                    cx.notify();
                }
                _ => {
                    if !mods.control && !mods.alt && !mods.platform {
                        if let Some(ch) = event.keystroke.key_char.as_deref() {
                            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                                self.new_root_input.push_str(ch);
                                cx.notify();
                            }
                        } else if key.len() == 1 {
                            self.new_root_input.push_str(key);
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }

        let rows = SettingsRow::all();
        match key {
            "escape" => {
                self.set_pane(ActivePane::Launcher, window, cx);
            }
            "up" => {
                self.settings_index = if self.settings_index == 0 {
                    rows.len() - 1
                } else {
                    self.settings_index - 1
                };
                self.settings_scroll.scroll_to_item(self.settings_index);
                self.animate_settings_highlight(cx);
                cx.notify();
            }
            "down" => {
                self.settings_index = (self.settings_index + 1) % rows.len();
                self.settings_scroll.scroll_to_item(self.settings_index);
                self.animate_settings_highlight(cx);
                cx.notify();
            }
            "tab" => {
                if mods.shift {
                    self.settings_index = if self.settings_index == 0 {
                        rows.len() - 1
                    } else {
                        self.settings_index - 1
                    };
                } else {
                    self.settings_index = (self.settings_index + 1) % rows.len();
                }
                self.settings_scroll.scroll_to_item(self.settings_index);
                self.animate_settings_highlight(cx);
                cx.notify();
            }
            "left" => {
                match rows[self.settings_index] {
                    SettingsRow::MaxResults => {
                        self.config.max_results = self.config.max_results.saturating_sub(10).max(10);
                        self.save_config();
                        cx.notify();
                    }
                    SettingsRow::Theme => {
                        self.config.theme = self.config.theme.prev();
                        self.save_config();
                        cx.notify();
                    }
                    _ => {}
                }
            }
            "right" => {
                match rows[self.settings_index] {
                    SettingsRow::MaxResults => {
                        self.config.max_results = (self.config.max_results + 10).min(200);
                        self.save_config();
                        cx.notify();
                    }
                    SettingsRow::Theme => {
                        self.config.theme = self.config.theme.next();
                        self.save_config();
                        cx.notify();
                    }
                    _ => {}
                }
            }
            "backspace" => {
                if rows[self.settings_index] == SettingsRow::SearchRoots
                    && self.config.search_roots.len() > 1
                {
                    self.config.search_roots.pop();
                    self.save_config();
                    self.trigger_reindex();
                    cx.notify();
                }
            }
            "enter" | "space" => {
                self.activate_settings_row(rows[self.settings_index], window, cx);
            }
            _ => {}
        }
    }

    fn activate_settings_row(
        &mut self,
        row: SettingsRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match row {
            SettingsRow::Hotkey => {
                self.recording_hotkey = true;
                self.hotkey_manager.set_paused(true);
                self.status_message = Some("Press a modifier + key (Esc to cancel, Backspace to clear)".into());
                cx.notify();
            }
            SettingsRow::ConfigureOsShortcut => {
                self.hotkey_manager.open_os_shortcut_config();
                self.status_message = Some("Opening system shortcut dialog...".into());
                cx.notify();
            }
            SettingsRow::SearchRoots => {
                self.adding_root = true;
                self.new_root_input.clear();
                cx.notify();
            }
            SettingsRow::ShowHidden => {
                self.config.show_hidden = !self.config.show_hidden;
                self.save_config();
                self.trigger_reindex();
                cx.notify();
            }
            SettingsRow::MaxResults => {
                self.config.max_results = if self.config.max_results >= 100 {
                    25
                } else {
                    self.config.max_results + 25
                };
                self.save_config();
                cx.notify();
            }
            SettingsRow::StartInTray => {
                self.config.start_in_tray = !self.config.start_in_tray;
                self.save_config();
                cx.notify();
            }
            SettingsRow::Blur => {
                self.config.blur = !self.config.blur;
                if self.config.blur {
                    window.set_background_appearance(WindowBackgroundAppearance::Blurred);
                    self.blur_appearance_active = true;
                }
                self.animate_blur(cx);
                let target_h = if self.config.blur {
                    self.window_height.clamp(Theme::SEARCH_BAR_HEIGHT, Theme::WINDOW_HEIGHT)
                } else {
                    Theme::WINDOW_HEIGHT
                };
                window.resize(size(px(Theme::WINDOW_WIDTH), px(target_h)));
                self.status_message = Some(if self.config.blur {
                    "Blur enabled (depends on OS compositor)".into()
                } else {
                    "Blur disabled".into()
                });
                self.save_config();
                cx.notify();
            }
            SettingsRow::Theme => {
                self.config.theme = self.config.theme.next();
                self.status_message = Some(format!("Theme: {}", self.config.theme.label()));
                self.save_config();
                cx.notify();
            }
            SettingsRow::Back => {
                self.set_pane(ActivePane::Launcher, window, cx);
            }
        }
    }

    fn render_launcher(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.results.len();
        let _ = (self.files_provider.is_indexing(), self.files_provider.indexed_count());
        let selected_index = self.selected_index;
        let view = cx.entity().clone();

        let query_display = if self.query.is_empty() {
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .w(px(1.5))
                        .h(px(18.0))
                        .bg(rgb(palette.text_secondary))
                        .rounded(px(1.0)),
                )
                .child(
                    div()
                        .text_color(rgb(palette.text_muted))
                        .child("Search files and commands..."),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .text_color(rgb(palette.text_primary))
                        .child(self.query.clone()),
                )
                .child(
                    div()
                        .w(px(1.5))
                        .h(px(18.0))
                        .bg(rgb(palette.text_secondary))
                        .rounded(px(1.0)),
                )
        };

        let (scroll_y, max_scroll_y) = {
            let base = &self.launcher_scroll.0.borrow().base_handle;
            (f32::from(base.offset().y), f32::from(base.max_offset().y))
        };
        let remaining_scroll = (max_scroll_y + scroll_y).max(0.0);
        let fade_strength = if max_scroll_y <= 1.0 {
            0.0
        } else {
            let rt = (remaining_scroll / 40.0).clamp(0.0, 1.0);
            rt * rt * (3.0 - 2.0 * rt)
        };
        let fade_bottom = 48.0 * fade_strength;

        let list = uniform_list("glimmer-results", count, {
            let results = self.results.clone();
            let view = view.clone();
            move |range, _window, _cx| {
                range
                    .map(|ix| {
                        let item = &results[ix];
                        let is_selected = ix == selected_index;
                        let (icon_svg, icon_bg, kind_label, app_icon_path) = match &item.icon {
                            ItemIcon::File { is_dir: true, .. } => {
                                (GlimmerAssets::FOLDER, Theme::ICON_DIR_BG, "Folder", None)
                            }
                            ItemIcon::File {
                                is_dir: false,
                                extension,
                            } => {
                                let is_text = extension.as_deref().is_some_and(|e| {
                                    matches!(
                                        e.to_ascii_lowercase().as_str(),
                                        "txt"
                                            | "md"
                                            | "markdown"
                                            | "rs"
                                            | "toml"
                                            | "json"
                                            | "yaml"
                                            | "yml"
                                            | "js"
                                            | "ts"
                                            | "tsx"
                                            | "jsx"
                                            | "py"
                                            | "sh"
                                            | "c"
                                            | "h"
                                            | "cpp"
                                            | "go"
                                            | "pdf"
                                            | "doc"
                                            | "docx"
                                            | "csv"
                                            | "log"
                                    )
                                });
                                let asset = if is_text {
                                    GlimmerAssets::FILE_TEXT
                                } else {
                                    GlimmerAssets::FILE
                                };
                                (asset, Theme::ICON_FILE_BG, "File", None)
                            }
                            ItemIcon::Command("cmd:settings") => {
                                (GlimmerAssets::SETTINGS, Theme::ICON_SETTINGS_BG, "Command", None)
                            }
                            ItemIcon::Command("cmd:quit") => {
                                (GlimmerAssets::QUIT, Theme::ICON_QUIT_BG, "Command", None)
                            }
                            ItemIcon::Command("cmd:reindex") => {
                                (GlimmerAssets::REFRESH, Theme::ICON_CMD_BG, "Command", None)
                            }
                            ItemIcon::Command(_) => {
                                (GlimmerAssets::REFRESH, Theme::ICON_CMD_BG, "Command", None)
                            }
                            ItemIcon::App { icon_path, .. } => {
                                (GlimmerAssets::APP, Theme::ICON_APP_BG, "App", icon_path.clone())
                            }
                        };
                        let action_to_run = item.primary_action().cloned();
                        let view_row = view.clone();
                        let icon_el = if let Some(path) = app_icon_path {
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .w(px(20.0))
                                .h(px(20.0))
                                .rounded(px(5.0))
                                .squircle()
                                .overflow_hidden()
                                .child(img(path).w(px(20.0)).h(px(20.0)))
                        } else {
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .w(px(20.0))
                                .h(px(20.0))
                                .rounded(px(5.0))
                                .squircle()
                                .bg(rgb(icon_bg))
                                .child(
                                    svg()
                                        .path(icon_svg)
                                        .w(px(14.0))
                                        .h(px(14.0))
                                        .text_color(rgb(Theme::ICON_TEXT)),
                                )
                        };

                        div()
                            .id(ix)
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .h(px(LAUNCHER_ROW_HEIGHT))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .squircle()
                            .cursor_pointer()
                            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                if let Some(act) = action_to_run.clone() {
                                    view_row.update(cx, |this, cx| {
                                        this.execute_action(act, window, cx);
                                    });
                                }
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .min_w_0()
                                    .flex_1()
                                    .overflow_hidden()
                                    .child(icon_el)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .min_w_0()
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(13.0))
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(item.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .text_size(px(12.0))
                                                    .text_color(rgb(palette.text_secondary))
                                                    .child(item.subtitle.clone()),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .pl(px(12.0))
                                    .text_size(px(12.0))
                                    .text_color(rgb(palette.text_secondary))
                                    .child(kind_label),
                            )
                    })
                    .collect()
            }
        })
        .track_scroll(&self.launcher_scroll)
        .flex_1()
        .w_full();

        let body = if count == 0 {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .text_color(rgb(palette.text_muted))
                .child(if self.query.is_empty() {
                    "Start typing to search files..."
                } else {
                    "No matching files or commands"
                })
                .into_any_element()
        } else {
            list.into_any_element()
        };

        let primary_label = self
            .results
            .get(self.selected_index)
            .and_then(|i| i.primary_action())
            .map(|a| a.label())
            .unwrap_or("Open");

        let footer_view_eq = view.clone();
        let footer_view_open = view.clone();
        let footer_view_actions = view.clone();
        let footer_view_backdrop = view.clone();
        let selected_actions: Vec<Action> = self
            .results
            .get(self.selected_index)
            .map(|i| i.actions.clone())
            .unwrap_or_default();
        let selected_action = selected_actions.first().cloned();
        let has_actions = !selected_actions.is_empty();
        let actions_menu_open = self.actions_menu_open && has_actions;
        let actions_menu_index = self.actions_menu_index;

        let show_results = !self.query.trim().is_empty();

        let mut root_col = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            // Search header (always visible; standalone when query is empty)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .h(px(Theme::SEARCH_BAR_HEIGHT))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .text_size(px(16.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .text_color(rgb(palette.text_secondary))
                                    .child("◆"),
                            )
                            .child(query_display),
                    ),
            );

        if show_results {
            let pill_top = self.highlight_y + scroll_y;

            // Section label
            root_col = root_col
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(18.0))
                        .pb(px(4.0))
                        .text_size(px(11.0))
                        .text_color(rgb(palette.text_secondary))
                        .child("Results"),
                )
                // Results list (relative viewport with smooth sliding highlight pill and native alpha fade)
                .child({
                    let mut container = div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .px(px(8.0))
                        .pb(px(6.0))
                        .overflow_hidden();

                    if count > 0 && fade_bottom > 0.5 {
                        container = container.fade_edges(px(0.0), px(fade_bottom));
                    }

                    let row_selected_bg = rgba(lerp_rgb_to_rgba(
                        palette.bg_row_selected,
                        palette.bg_row_selected_blur,
                        self.blur_t,
                    ));
                    if count > 0 {
                        container = container.child(
                            div()
                                .absolute()
                                .top(px(pill_top))
                                .left(px(8.0))
                                .right(px(8.0))
                                .h(px(LAUNCHER_ROW_HEIGHT))
                                .rounded(px(8.0))
                                .squircle()
                                .bg(row_selected_bg),
                        );
                    }

                    container.child(body)
                });

            // Raycast-style bottom bar with floating liquid-glass action pill
            root_col = root_col.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .pt(px(6.0))
                    .pb(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                glass_pill(
                                    self.blur_t,
                                    palette,
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .text_size(px(11.0))
                                        .text_color(rgb(palette.text_secondary))
                                        .cursor_pointer()
                                        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                            footer_view_eq.update(cx, |this, cx| {
                                                this.set_pane(ActivePane::Settings, window, cx);
                                            });
                                        })
                                        .child(
                                            svg()
                                                .path(GlimmerAssets::SETTINGS)
                                                .w(px(18.0))
                                                .h(px(18.0))
                                                .text_color(rgb(palette.text_secondary)),
                                        ),
                                ),
                            ),
                    )
                    .child(
                        glass_pill(
                            self.blur_t,
                            palette,
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .px(px(14.0))
                                .h(px(36.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .text_size(px(11.5))
                                        .text_color(rgb(palette.text_primary))
                                        .cursor_pointer()
                                        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                            if let Some(act) = selected_action.clone() {
                                                footer_view_open.update(cx, |this, cx| {
                                                    this.execute_action(act, window, cx);
                                                });
                                            }
                                        })
                                        .child(primary_label)
                                        .child(keycap("↵", self.blur_t, palette)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .text_size(px(11.5))
                                        .text_color(if actions_menu_open {
                                            rgb(palette.text_primary)
                                        } else {
                                            rgb(palette.text_secondary)
                                        })
                                        .cursor_pointer()
                                        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                            cx.stop_propagation();
                                            footer_view_actions.update(cx, |this, cx| {
                                                let has = this
                                                    .results
                                                    .get(this.selected_index)
                                                    .is_some_and(|i| !i.actions.is_empty());
                                                if this.actions_menu_open {
                                                    this.actions_menu_open = false;
                                                    this.actions_menu_index = 0;
                                                } else if has {
                                                    this.actions_menu_open = true;
                                                    this.actions_menu_index = 0;
                                                    this.snap_actions_menu_highlight();
                                                }
                                                cx.notify();
                                            });
                                        })
                                        .child("Actions")
                                        .child(keycap("Ctrl", self.blur_t, palette))
                                        .child(keycap("K", self.blur_t, palette)),
                                ),
                        ),
                    ),
            );

            if actions_menu_open {
                let row_selected_bg = rgba(lerp_rgb_to_rgba(
                    palette.bg_row_selected,
                    palette.bg_row_selected_blur,
                    self.blur_t,
                ));
                let menu_bg = rgba(lerp_rgb_to_rgba(
                    palette.bg_window,
                    palette.bg_window_blur,
                    self.blur_t,
                ));
                let menu_border = rgba(lerp_rgb_to_rgba(
                    palette.border_keycap,
                    palette.border_blur,
                    self.blur_t,
                ));

                let mut menu_col = div()
                    .absolute()
                    .bottom(px(54.0))
                    .right(px(10.0))
                    .min_w(px(210.0))
                    .p(px(ACTIONS_MENU_PAD))
                    .rounded(px(12.0))
                    .squircle()
                    .bg(menu_bg)
                    .border_1()
                    .border_color(menu_border)
                    .shadow(vec![BoxShadow {
                        color: rgba(0x00000055).into(),
                        offset: point(px(0.0), px(4.0)),
                        blur_radius: px(12.0),
                        spread_radius: px(0.0),
                        inset: false,
                    }])
                    .flex()
                    .flex_col()
                    .gap(px(ACTIONS_MENU_ROW_GAP))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .absolute()
                            .top(px(self.actions_menu_highlight_y))
                            .left(px(ACTIONS_MENU_PAD))
                            .right(px(ACTIONS_MENU_PAD))
                            .h(px(ACTIONS_MENU_ROW_HEIGHT))
                            .rounded(px(7.0))
                            .squircle()
                            .bg(row_selected_bg),
                    );
                if self.blur_t > 0.001 {
                    menu_col = menu_col.backdrop_blur(px(16.0 * self.blur_t));
                }

                for (ix, action) in selected_actions.iter().enumerate() {
                    let is_active = ix == actions_menu_index;
                    let act = action.clone();
                    let row_view = view.clone();
                    let shortcuts: &[&'static str] = match action {
                        Action::OpenPath(_) | Action::LaunchApp { .. } => &["↵"],
                        Action::RevealInFileManager(_) => &["Ctrl", "↵"],
                        Action::CopyToClipboard(_) => &["Ctrl", "Y"],
                        Action::OpenSettings => &["Ctrl", ","],
                        Action::ReindexFiles | Action::QuitApp => &[],
                    };

                    let mut shortcut_row = div().flex().items_center().gap(px(4.0));
                    for s in shortcuts {
                        shortcut_row = shortcut_row.child(keycap(s, self.blur_t, palette));
                    }

                    let row = div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .px(px(10.0))
                        .h(px(ACTIONS_MENU_ROW_HEIGHT))
                        .rounded(px(7.0))
                        .squircle()
                        .text_size(px(12.0))
                        .text_color(if is_active {
                            rgb(palette.text_primary)
                        } else {
                            rgb(palette.text_secondary)
                        })
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            row_view.update(cx, |this, cx| {
                                this.actions_menu_open = false;
                                this.actions_menu_index = 0;
                                this.execute_action(act.clone(), window, cx);
                                cx.notify();
                            });
                        })
                        .child(action.label())
                        .child(shortcut_row);

                    menu_col = menu_col.child(row);
                }

                // Dismiss backdrop behind the menu
                root_col = root_col
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                cx.stop_propagation();
                                footer_view_backdrop.update(cx, |this, cx| {
                                    this.actions_menu_open = false;
                                    this.actions_menu_index = 0;
                                    cx.notify();
                                });
                            }),
                    )
                    .child(menu_col);
            }
        }

        root_col
    }

    fn render_settings(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = SettingsRow::all();
        let active_idx = self.settings_index;
        let view = cx.entity().clone();

        let hotkey_value = if self.recording_hotkey {
            "Press combo now... (Esc cancels)".to_string()
        } else if let Some(os_label) = &self.os_shortcut_label
            && !os_label.is_empty()
        {
            os_label.clone()
        } else {
            self.config
                .hotkey
                .as_ref()
                .map(|h| h.display())
                .unwrap_or_else(|| "Unset".into())
        };

        let roots_label = if self.adding_root {
            format!("Add dir: {}_", self.new_root_input)
        } else {
            self.config
                .search_roots
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };

        let mut list_container = div()
            .id("glimmer-settings-scroll")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.settings_scroll)
            .gap(px(SETTINGS_ROW_GAP))
            .p(px(SETTINGS_PAD_TOP));

        for (ix, row) in rows.iter().copied().enumerate() {
            let focused = ix == active_idx;
            let (title, subtitle, value) = match row {
                SettingsRow::Hotkey => (
                    "Launch Hotkey",
                    self.hotkey_manager.backend_label(),
                    hotkey_value.clone(),
                ),
                SettingsRow::ConfigureOsShortcut => (
                    "Configure Global Shortcut",
                    "Open the desktop's native GlobalShortcuts portal dialog",
                    "Press ↵".into(),
                ),
                SettingsRow::SearchRoots => (
                    "Search Roots",
                    "Press ↵ to add a directory, Backspace to remove last",
                    roots_label.clone(),
                ),
                SettingsRow::ShowHidden => (
                    "Show Hidden Files",
                    "Include dotfiles when scanning search roots",
                    if self.config.show_hidden {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::MaxResults => (
                    "Max Results",
                    "Use ← / → or ↵ to adjust result limit",
                    self.config.max_results.to_string(),
                ),
                SettingsRow::StartInTray => (
                    "Start Minimized to Tray",
                    "Keep Glimmer hidden in the system tray on startup",
                    if self.config.start_in_tray {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::Blur => (
                    "Blur",
                    "Use translucent window background blur",
                    if self.config.blur {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::Theme => (
                    "Theme",
                    "Use ← / → or ↵ to switch System / Light / Dark",
                    self.config.theme.label().into(),
                ),
                SettingsRow::Back => (
                    "Back to Launcher",
                    "Or press Esc at any time",
                    "←".into(),
                ),
            };

            let view_row = view.clone();
            list_container = list_container.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .h(px(SETTINGS_ROW_HEIGHT))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        view_row.update(cx, |this, cx| {
                            this.settings_index = ix;
                            this.animate_settings_highlight(cx);
                            this.activate_settings_row(row, window, cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(rgb(palette.text_primary))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(palette.text_muted))
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .squircle()
                            .bg(rgba(lerp_rgb_to_rgba(
                                palette.bg_keycap,
                                palette.bg_keycap_blur,
                                self.blur_t,
                            )))
                            .text_size(px(11.0))
                            .text_color(if focused {
                                rgb(palette.text_primary)
                            } else {
                                rgb(palette.text_secondary)
                            })
                            .child(value),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .size_full()
            // Header
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .h(px(52.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .text_size(px(15.0))
                            .text_color(rgb(palette.text_primary))
                            .child("Glimmer Settings"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(palette.text_muted))
                            .child(SharedString::from(
                                Config::config_path().display().to_string(),
                            )),
                    ),
            )
            // Settings rows (relative viewport with smooth sliding highlight pill)
            .child({
                let scroll_y: f32 = self.settings_scroll.offset().y.into();
                let pill_top = self.settings_highlight_y + scroll_y;

                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .top(px(pill_top))
                            .left(px(SETTINGS_PAD_TOP))
                            .right(px(SETTINGS_PAD_TOP))
                            .h(px(SETTINGS_ROW_HEIGHT))
                            .rounded(px(8.0))
                            .squircle()
                            .bg(rgba(lerp_rgb_to_rgba(
                                palette.bg_row_selected,
                                palette.bg_row_selected_blur,
                                self.blur_t,
                            ))),
                    )
                    .child(list_container)
            })
            // Footer
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .pt(px(6.0))
                    .pb(px(10.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(palette.text_muted))
                            .child(
                                self.status_message
                                    .clone()
                                    .unwrap_or_else(|| "↑↓ / Tab Move · ↵ / Space Activate".into()),
                            ),
                    )
                    .child(
                        glass_pill(
                            self.blur_t,
                            palette,
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(12.0))
                                .h(px(36.0))
                                .text_size(px(11.5))
                                .text_color(rgb(palette.text_secondary))
                                .cursor_pointer()
                                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                    view.update(cx, |this, cx| {
                                        this.set_pane(ActivePane::Launcher, window, cx);
                                    });
                                })
                                .child("Back")
                                .child(keycap("Esc", self.blur_t, palette)),
                        ),
                    ),
            )
    }
}

fn paint_specular_rim(
    bounds: gpui::Bounds<gpui::Pixels>,
    corner_radius: Option<f32>,
    blur_t: f32,
    palette: Palette,
    window: &mut Window,
) {
    let inset = 0.5_f32;
    let w = (f32::from(bounds.size.width) - inset * 2.0).max(0.0);
    let h = (f32::from(bounds.size.height) - inset * 2.0).max(0.0);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let x = f32::from(bounds.origin.x) + inset;
    let y = f32::from(bounds.origin.y) + inset;
    let r = corner_radius
        .unwrap_or_else(|| h * 0.5)
        .min(w * 0.5)
        .min(h * 0.5);
    let radii = point(px(r), px(r));

    let rim_a = lerp_rgba(palette.glass_pill_rim_a, palette.glass_pill_rim_a_blur, blur_t);
    let rim_b = lerp_rgba(palette.glass_pill_rim_b, palette.glass_pill_rim_b_blur, blur_t);
    let rim_a_end = rim_a & 0xffffff00;
    let rim_b_end = rim_b & 0xffffff00;

    let build_outline = || {
        let mut b = PathBuilder::stroke(px(1.0));
        b.move_to(point(px(x + r), px(y)));
        if w - 2.0 * r > 0.01 {
            b.line_to(point(px(x + w - r), px(y)));
        }
        b.arc_to(radii, px(0.0), false, true, point(px(x + w), px(y + r)));
        if h - 2.0 * r > 0.01 {
            b.line_to(point(px(x + w), px(y + h - r)));
        }
        b.arc_to(radii, px(0.0), false, true, point(px(x + w - r), px(y + h)));
        if w - 2.0 * r > 0.01 {
            b.line_to(point(px(x + r), px(y + h)));
        }
        b.arc_to(radii, px(0.0), false, true, point(px(x), px(y + h - r)));
        if h - 2.0 * r > 0.01 {
            b.line_to(point(px(x), px(y + r)));
        }
        b.arc_to(radii, px(0.0), false, true, point(px(x + r), px(y)));
        b.close();
        b.build()
    };

    if let Ok(path) = build_outline() {
        window.paint_path(
            path,
            linear_gradient(
                8.0,
                linear_color_stop(rgba(rim_a), 0.0),
                linear_color_stop(rgba(rim_a_end), 0.42),
            ),
        );
    }
    if let Ok(path) = build_outline() {
        window.paint_path(
            path,
            linear_gradient(
                188.0,
                linear_color_stop(rgba(rim_b), 0.0),
                linear_color_stop(rgba(rim_b_end), 0.42),
            ),
        );
    }
}

fn glass_pill(blur_t: f32, palette: Palette, el: gpui::Div) -> gpui::Div {
    let bg_top = lerp_rgba(
        palette.glass_pill_bg_top,
        palette.glass_pill_bg_top_blur,
        blur_t,
    );
    let bg_bottom = lerp_rgba(
        palette.glass_pill_bg_bottom,
        palette.glass_pill_bg_bottom_blur,
        blur_t,
    );

    el.relative()
        .rounded(px(999.0))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(bg_top), 0.0),
            linear_color_stop(rgba(bg_bottom), 1.0),
        ))
        .shadow(vec![BoxShadow {
            color: rgba(palette.glass_pill_shadow).into(),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(3.4),
            spread_radius: px(0.0),
            inset: false,
        }])
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    paint_specular_rim(bounds, None, blur_t, palette, window);
                },
            )
            .absolute()
            .inset_0(),
        )
}

fn keycap(label: &'static str, blur_t: f32, palette: Palette) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(18.0))
        .h(px(18.0))
        .px(px(4.0))
        .rounded(px(4.0))
        .squircle()
        .bg(rgba(lerp_rgb_to_rgba(
            palette.bg_keycap,
            palette.bg_keycap_blur,
            blur_t,
        )))
        .border_1()
        .border_color(rgba(lerp_rgb_to_rgba(
            palette.border_keycap,
            palette.border_keycap_blur,
            blur_t,
        )))
        .text_size(px(10.0))
        .text_color(rgb(palette.text_secondary))
        .child(label)
}

impl Focusable for GlimmerRoot {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GlimmerRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.config.blur && self.blur_t <= 0.001 && self.blur_appearance_active {
            window.set_background_appearance(WindowBackgroundAppearance::Transparent);
            self.blur_appearance_active = false;
        }
        let palette = Theme::resolve(self.config.theme, window.appearance());
        let card_height = self.window_height.clamp(Theme::SEARCH_BAR_HEIGHT, Theme::WINDOW_HEIGHT);
        if self.config.blur {
            // Wait a couple frames so Wayland/Mutter commits the centered full-height
            // initial placement before shrinking the window height to the compact bar.
            if self.blur_frames_rendered < 2 {
                self.blur_frames_rendered += 1;
                cx.notify();
            } else {
                let current_h: f32 = window.viewport_size().height.into();
                if (current_h - card_height).abs() > 0.5 {
                    window.resize(size(px(Theme::WINDOW_WIDTH), px(card_height)));
                }
            }
        }
        let border_col = lerp_rgba(
            palette.border_blur & 0xffffff00,
            palette.border_blur,
            self.blur_t,
        );
        let blur_t = self.blur_t;
        let card = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .h(px(card_height))
            .bg(rgba(lerp_rgb_to_rgba(
                palette.bg_window,
                palette.bg_window_blur,
                blur_t,
            )))
            .border_1()
            .border_color(rgba(border_col))
            .rounded(px(16.0))
            .squircle()
            .overflow_hidden()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(match self.pane {
                ActivePane::Launcher => self.render_launcher(palette, cx).into_any_element(),
                ActivePane::Settings => self.render_settings(palette, cx).into_any_element(),
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        paint_specular_rim(bounds, Some(16.0), blur_t, palette, window);
                    },
                )
                .absolute()
                .inset_0(),
            );

        div()
            .key_context("Glimmer")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.remove_window();
            })
            .flex()
            .flex_col()
            .justify_start()
            .size_full()
            .bg(rgba(0x00000000))
            .child(card)
    }
}

fn expand_tilde(input: &str) -> PathBuf {
    if let Some(rest) = input.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    if input == "~"
        && let Some(home) = dirs::home_dir()
    {
        return home;
    }
    PathBuf::from(input)
}
