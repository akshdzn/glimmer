use crate::hotkey::HotkeyManager;
use crate::theme::Theme;
use glimmer_core::{
    Action, Config, Hotkey, HotkeyCode, ItemIcon, ProviderRegistry, Query, SearchItem,
    SearchProvider,
};
use glimmer_files::FileSearchProvider;
use glimmer_files::actions::{open_path, reveal_in_file_manager};
use gpui::{
    App, ClipboardItem, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, ScrollHandle, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, UniformListScrollHandle, Window, div, px, rgb, rgba,
    uniform_list,
};
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{info, warn};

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
    files_provider: Arc<FileSearchProvider>,
    hotkey_manager: Arc<HotkeyManager>,

    // Launcher state
    query: String,
    results: Vec<SearchItem>,
    selected_index: usize,
    launcher_scroll: UniformListScrollHandle,
    settings_button_focused: bool,

    // Settings state
    settings_index: usize,
    settings_scroll: ScrollHandle,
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
        files_provider: Arc<FileSearchProvider>,
        hotkey_manager: Arc<HotkeyManager>,
        os_shortcut_label: Option<String>,
        status_message: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let mut this = Self {
            pane: initial_pane,
            focus_handle,
            config,
            registry,
            files_provider,
            hotkey_manager,
            query: String::new(),
            results: Vec::new(),
            selected_index: 0,
            launcher_scroll: UniformListScrollHandle::new(),
            settings_button_focused: false,
            // Settings state
            settings_index: 0,
            settings_scroll: ScrollHandle::new(),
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
        self.settings_button_focused = false;
        self.hotkey_manager.set_paused(false);
        if pane == ActivePane::Launcher {
            self.refresh_results();
        }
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
        self.files_provider.reindex(self.config.clone());
        self.status_message = Some("Reindexing files...".into());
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

        match key {
            "escape" => {
                window.remove_window();
            }
            "tab" => {
                self.settings_button_focused = !self.settings_button_focused;
                cx.notify();
            }
            "up" => {
                self.settings_button_focused = false;
                if !self.results.is_empty() {
                    if self.selected_index == 0 {
                        self.selected_index = self.results.len() - 1;
                    } else {
                        self.selected_index -= 1;
                    }
                    self.launcher_scroll
                        .scroll_to_item(self.selected_index, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "down" => {
                self.settings_button_focused = false;
                if !self.results.is_empty() {
                    self.selected_index = (self.selected_index + 1) % self.results.len();
                    self.launcher_scroll
                        .scroll_to_item(self.selected_index, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "enter" => {
                if self.settings_button_focused {
                    self.set_pane(ActivePane::Settings, window, cx);
                    return;
                }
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
                self.settings_button_focused = false;
                if mods.control {
                    self.query.clear();
                } else {
                    self.query.pop();
                }
                self.selected_index = 0;
                self.refresh_results();
                self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
            _ => {
                if !mods.control && !mods.alt && !mods.platform {
                    if let Some(ch) = event.keystroke.key_char.as_deref() {
                        if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                            self.settings_button_focused = false;
                            self.query.push_str(ch);
                            self.selected_index = 0;
                            self.refresh_results();
                            cx.notify();
                        }
                    } else if key.len() == 1 {
                        self.settings_button_focused = false;
                        self.query.push_str(key);
                        self.selected_index = 0;
                        self.refresh_results();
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
                cx.notify();
            }
            "down" => {
                self.settings_index = (self.settings_index + 1) % rows.len();
                self.settings_scroll.scroll_to_item(self.settings_index);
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
                cx.notify();
            }
            "left" => {
                if rows[self.settings_index] == SettingsRow::MaxResults {
                    self.config.max_results = self.config.max_results.saturating_sub(10).max(10);
                    self.save_config();
                    cx.notify();
                }
            }
            "right" => {
                if rows[self.settings_index] == SettingsRow::MaxResults {
                    self.config.max_results = (self.config.max_results + 10).min(200);
                    self.save_config();
                    cx.notify();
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
            SettingsRow::Back => {
                self.set_pane(ActivePane::Launcher, window, cx);
            }
        }
    }

    fn render_launcher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.results.len();
        let indexing = self.files_provider.is_indexing();
        let indexed = self.files_provider.indexed_count();
        let selected_index = self.selected_index;
        let view = cx.entity().clone();

        let query_display = if self.query.is_empty() {
            div()
                .text_color(rgb(Theme::TEXT_MUTED))
                .child("Search files or type 'settings'...")
        } else {
            div()
                .text_color(rgb(Theme::TEXT_PRIMARY))
                .child(self.query.clone())
        };

        let status_pill = if indexing {
            div()
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(6.0))
                .bg(rgb(Theme::BG_BADGE))
                .text_size(px(11.0))
                .text_color(rgb(Theme::TEXT_ACCENT))
                .child(format!("Indexing {indexed}..."))
        } else {
            div()
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(6.0))
                .bg(rgb(Theme::BG_BADGE))
                .text_size(px(11.0))
                .text_color(rgb(Theme::TEXT_MUTED))
                .child(format!("{indexed} files"))
        };

        let settings_btn = div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(if self.settings_button_focused {
                rgb(Theme::BORDER_FOCUS)
            } else {
                rgba(0x00000000)
            })
            .bg(if self.settings_button_focused {
                rgb(Theme::BG_ROW_SELECTED)
            } else {
                rgba(0x00000000)
            })
            .text_size(px(12.0))
            .text_color(rgb(Theme::TEXT_SECONDARY))
            .cursor_pointer()
            .on_mouse_down(gpui::MouseButton::Left, {
                let view = view.clone();
                move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.set_pane(ActivePane::Settings, window, cx);
                    });
                }
            })
            .child("Settings");

        let list = uniform_list("glimmer-results", count, {
            let results = self.results.clone();
            let view = view.clone();
            move |range, _window, _cx| {
                range
                    .map(|ix| {
                        let item = &results[ix];
                        let is_selected = ix == selected_index;
                        let badge = match &item.icon {
                            ItemIcon::File { is_dir: true, .. } => "DIR",
                            ItemIcon::File { is_dir: false, .. } => "FILE",
                            ItemIcon::Command(_) => "CMD",
                        };
                        let action_to_run = item.primary_action().cloned();
                        let view_row = view.clone();

                        div()
                            .id(ix)
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .h(px(44.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .bg(if is_selected {
                                rgb(Theme::BG_ROW_SELECTED)
                            } else {
                                rgba(0x00000000)
                            })
                            .border_1()
                            .border_color(if is_selected {
                                rgb(Theme::BORDER_FOCUS)
                            } else {
                                rgba(0x00000000)
                            })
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
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .px(px(5.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(rgb(Theme::BG_BADGE))
                                            .text_size(px(10.0))
                                            .text_color(if matches!(item.icon, ItemIcon::Command(_)) {
                                                rgb(Theme::TEXT_ACCENT)
                                            } else {
                                                rgb(Theme::TEXT_SECONDARY)
                                            })
                                            .child(badge),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .text_color(rgb(Theme::TEXT_PRIMARY))
                                                    .child(item.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(rgb(Theme::TEXT_MUTED))
                                                    .child(item.subtitle.clone()),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(Theme::TEXT_MUTED))
                                    .child(if is_selected {
                                        item.primary_action().map(|a| a.label()).unwrap_or("")
                                    } else {
                                        ""
                                    }),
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
                .text_color(rgb(Theme::TEXT_MUTED))
                .child(if self.query.is_empty() {
                    "Start typing to search files..."
                } else {
                    "No matching files or commands"
                })
                .into_any_element()
        } else {
            list.into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            // Search header
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .h(px(54.0))
                    .border_b_1()
                    .border_color(rgb(Theme::BORDER_SUBTLE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .text_size(px(16.0))
                            .child(
                                div()
                                    .text_color(rgb(Theme::TEXT_ACCENT))
                                    .child("✦"),
                            )
                            .child(query_display),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(status_pill)
                            .child(settings_btn),
                    ),
            )
            // Results list
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p(px(8.0))
                    .overflow_hidden()
                    .child(body),
            )
            // Footer
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(14.0))
                    .h(px(34.0))
                    .border_t_1()
                    .border_color(rgb(Theme::BORDER_SUBTLE))
                    .bg(rgb(Theme::BG_SURFACE))
                    .text_size(px(11.0))
                    .text_color(rgb(Theme::TEXT_MUTED))
                    .child(
                        self.status_message
                            .clone()
                            .unwrap_or_else(|| "↑↓ Navigate · ↵ Open · Ctrl+↵ Reveal · Ctrl+Y Copy".into()),
                    )
                    .child("Ctrl+, Settings · Esc Hide"),
            )
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
            .gap(px(6.0))
            .p(px(12.0));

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
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(8.0))
                    .bg(if focused {
                        rgb(Theme::BG_ROW_SELECTED)
                    } else {
                        rgb(Theme::BG_SURFACE)
                    })
                    .border_1()
                    .border_color(if focused {
                        rgb(Theme::BORDER_FOCUS)
                    } else {
                        rgb(Theme::BORDER_SUBTLE)
                    })
                    .cursor_pointer()
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        view_row.update(cx, |this, cx| {
                            this.settings_index = ix;
                            this.activate_settings_row(row, window, cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(rgb(Theme::TEXT_PRIMARY))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(Theme::TEXT_MUTED))
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .bg(rgb(Theme::BG_KEYCAP))
                            .text_size(px(12.0))
                            .text_color(if focused {
                                rgb(Theme::TEXT_ACCENT)
                            } else {
                                rgb(Theme::TEXT_SECONDARY)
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
                    .h(px(54.0))
                    .border_b_1()
                    .border_color(rgb(Theme::BORDER_SUBTLE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .text_size(px(15.0))
                            .text_color(rgb(Theme::TEXT_PRIMARY))
                            .child("Glimmer Settings"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(Theme::TEXT_MUTED))
                            .child(SharedString::from(
                                Config::config_path().display().to_string(),
                            )),
                    ),
            )
            // Settings rows (constrained flex viewport wrapping the scroll container)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(list_container),
            )
            // Footer
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(14.0))
                    .h(px(34.0))
                    .border_t_1()
                    .border_color(rgb(Theme::BORDER_SUBTLE))
                    .bg(rgb(Theme::BG_SURFACE))
                    .text_size(px(11.0))
                    .text_color(rgb(Theme::TEXT_MUTED))
                    .child(
                        self.status_message
                            .clone()
                            .unwrap_or_else(|| "↑↓ / Tab Move · ↵ / Space Activate".into()),
                    )
                    .child("Esc Back"),
            )
    }
}

impl Focusable for GlimmerRoot {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GlimmerRoot {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Glimmer")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(Theme::BG_WINDOW))
            .border_1()
            .border_color(rgb(Theme::BORDER_SUBTLE))
            .rounded(px(12.0))
            .overflow_hidden()
            .child(match self.pane {
                ActivePane::Launcher => self.render_launcher(cx).into_any_element(),
                ActivePane::Settings => self.render_settings(cx).into_any_element(),
            })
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
