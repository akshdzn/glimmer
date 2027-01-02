use crate::assets::GlimmerAssets;
use crate::calc::CalculatorProvider;
use crate::hotkey::HotkeyManager;
use crate::sys::{SystemState, apply_command, read_system_state};
use crate::theme::{Palette, Theme, lerp_rgb_to_rgba, lerp_rgba};
use glimmer_apps::AppSearchProvider;
use glimmer_apps::actions::launch_app;
use glimmer_core::{
    Action, Config, Hotkey, HotkeyCode, ItemIcon, ProviderRegistry, Query, SearchItem,
    SearchProvider,
};
use glimmer_files::FileSearchProvider;
use glimmer_files::actions::{open_path, reveal_in_file_manager};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, BoxShadow, ClipboardItem, ClipboardKind, Context, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, PathBuilder, Render,
    ScrollHandle, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    UniformListScrollHandle, Window, WindowBackgroundAppearance, canvas, div, img,
    linear_color_stop, linear_gradient, point, px, rgb, rgba, svg, uniform_list,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tracing::{info, warn};

const LAUNCHER_ROW_HEIGHT: f32 = 36.0;
const SETTINGS_ROW_HEIGHT: f32 = LAUNCHER_ROW_HEIGHT;
const SETTINGS_ROW_GAP: f32 = 2.0;
const SETTINGS_PAD_TOP: f32 = 0.0;
const SETTINGS_LIST_PAD_X: f32 = 8.0;
const ACTIONS_MENU_ROW_HEIGHT: f32 = 30.0;
const ACTIONS_MENU_ROW_GAP: f32 = 2.0;
const ACTIONS_MENU_PAD: f32 = 5.0;

fn settings_row_top(ix: usize) -> f32 {
    SETTINGS_PAD_TOP + ix as f32 * (SETTINGS_ROW_HEIGHT + SETTINGS_ROW_GAP)
}

fn actions_menu_row_top(ix: usize) -> f32 {
    ACTIONS_MENU_PAD + ix as f32 * (ACTIONS_MENU_ROW_HEIGHT + ACTIONS_MENU_ROW_GAP)
}

/// Estimate how many pixels a row's subtitle overflows its single-line slot.
fn estimate_subtitle_overflow(item: &SearchItem) -> f32 {
    if item.subtitle.is_empty() {
        return 0.0;
    }
    let kind_width = match &item.icon {
        ItemIcon::File { is_dir: true, .. } => 48.0,
        ItemIcon::File { is_dir: false, .. } => 32.0,
        ItemIcon::Command("cmd:calc") => 36.0,
        ItemIcon::Command(_) => 64.0,
        ItemIcon::App { .. } => 34.0,
    };
    let is_calc = item.provider_id == "calc";
    let title_char_w = if is_calc { 9.5 } else { 7.1 };
    let title_width = item.title.chars().count() as f32 * title_char_w;
    // Window (660) - list pad (16) - row pad (20) - icon+gap (30) - title - gap (8) - kind+pl (kind+12)
    let available = (Theme::WINDOW_WIDTH - 16.0 - 20.0 - 30.0 - title_width - 8.0 - kind_width - 12.0)
        .max(0.0);
    let subtitle_width = item.subtitle.chars().count() as f32 * 6.5;
    (subtitle_width - available).max(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePane {
    Launcher,
    Settings,
    SystemControls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SysRow {
    Volume,
    Brightness,
    Wifi,
    Bluetooth,
    DarkMode,
    Back,
}

impl SysRow {
    const ALL: &'static [Self] = &[
        Self::Volume,
        Self::Brightness,
        Self::Wifi,
        Self::Bluetooth,
        Self::DarkMode,
        Self::Back,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Settings,
    Plugins,
}

impl SettingsTab {
    fn all() -> &'static [Self] {
        &[Self::Settings, Self::Plugins]
    }

    fn label(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::Plugins => "Plugins",
        }
    }

    fn toggle(self) -> Self {
        match self {
            Self::Settings => Self::Plugins,
            Self::Plugins => Self::Settings,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivePluginFilter {
    Apps,
    Files,
    Calc,
}

impl ActivePluginFilter {
    fn provider_id(self) -> &'static str {
        match self {
            Self::Apps => "apps",
            Self::Files => "files",
            Self::Calc => "calc",
        }
    }

    fn section_label(self) -> &'static str {
        match self {
            Self::Apps => "Apps",
            Self::Files => "Files",
            Self::Calc => "Calculator",
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::Apps => "Search apps...",
            Self::Files => "Search files...",
            Self::Calc => "Enter a math expression...",
        }
    }

    fn accent_bg(self) -> u32 {
        match self {
            Self::Apps => Theme::ICON_APP_BG,
            Self::Files => Theme::ICON_DIR_BG,
            Self::Calc => Theme::ICON_CALC_BG,
        }
    }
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
    AppSearch,
    FileSearch,
    Calculator,
    SystemControls,
    Back,
}

impl SettingsRow {
    fn for_tab(tab: SettingsTab) -> &'static [Self] {
        match tab {
            SettingsTab::Settings => {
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
            SettingsTab::Plugins => &[
                Self::AppSearch,
                Self::FileSearch,
                Self::Calculator,
                Self::SystemControls,
                Self::Back,
            ],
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
    calc_provider: Arc<CalculatorProvider>,
    hotkey_manager: Arc<HotkeyManager>,

    // Launcher state
    query: String,
    query_cursor: usize,
    active_filter: Option<ActivePluginFilter>,
    results: Vec<SearchItem>,
    selected_index: usize,
    launcher_scroll: UniformListScrollHandle,
    highlight_y: f32,
    highlight_anim_gen: usize,
    marquee_offset: f32,
    marquee_anim_gen: usize,
    actions_menu_open: bool,
    actions_menu_index: usize,
    actions_menu_highlight_y: f32,
    actions_menu_highlight_anim_gen: usize,

    // Window height animation
    window_height: f32,
    resize_anim_gen: usize,
    #[cfg(not(target_os = "windows"))]
    blur_frames_rendered: u8,
    blur_t: f32,
    blur_anim_gen: usize,
    blur_appearance_active: bool,
    #[cfg(target_os = "windows")]
    backdrop: Option<crate::win32::BlurredBackdrop>,
    #[cfg(target_os = "windows")]
    backdrop_cache: Option<(usize, Arc<gpui::RenderImage>)>,
    #[cfg(not(target_os = "windows"))]
    backdrop: Option<()>,

    // Settings state
    settings_tab: SettingsTab,
    settings_tabs_focused: bool,
    settings_index: usize,
    settings_scroll: ScrollHandle,
    settings_highlight_y: f32,
    settings_highlight_anim_gen: usize,
    recording_hotkey: bool,
    adding_root: bool,
    new_root_input: String,
    editing_shortcut: Option<ActivePluginFilter>,
    editing_sys_shortcut: bool,
    shortcut_input: String,
    os_shortcut_label: Option<String>,
    status_message: Option<String>,

    // System controls state
    sys_state: SystemState,
    sys_index: usize,
    sys_highlight_y: f32,
    sys_highlight_anim_gen: usize,
    sys_vol_display: f32,
    sys_bright_display: f32,
    sys_slider_anim_gen: usize,
    dark_mode_override: Option<bool>,
    theme_t: Option<f32>,
    theme_target_dark: Option<bool>,
    theme_anim_gen: usize,
}

impl GlimmerRoot {
    pub fn new(
        initial_pane: ActivePane,
        config: Config,
        registry: Arc<ProviderRegistry>,
        apps_provider: Arc<AppSearchProvider>,
        files_provider: Arc<FileSearchProvider>,
        calc_provider: Arc<CalculatorProvider>,
        hotkey_manager: Arc<HotkeyManager>,
        os_shortcut_label: Option<String>,
        status_message: Option<String>,
        #[cfg(target_os = "windows")]
        backdrop: Option<crate::win32::BlurredBackdrop>,
        #[cfg(not(target_os = "windows"))]
        backdrop: Option<()>,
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
            calc_provider,
            hotkey_manager,
            query: String::new(),
            query_cursor: 0,
            active_filter: None,
            results: Vec::new(),
            selected_index: 0,
            launcher_scroll: UniformListScrollHandle::new(),
            highlight_y: 0.0,
            highlight_anim_gen: 0,
            marquee_offset: 0.0,
            marquee_anim_gen: 0,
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
            #[cfg(not(target_os = "windows"))]
            blur_frames_rendered: 0,
            blur_t: if initial_blur { 1.0 } else { 0.0 },
            blur_anim_gen: 0,
            blur_appearance_active: initial_blur,
            backdrop,
            #[cfg(target_os = "windows")]
            backdrop_cache: None,

            // Settings state
            settings_tab: SettingsTab::Settings,
            settings_tabs_focused: false,
            settings_index: 0,
            settings_scroll: ScrollHandle::new(),
            settings_highlight_y: SETTINGS_PAD_TOP,
            settings_highlight_anim_gen: 0,
            recording_hotkey: false,
            adding_root: false,
            new_root_input: String::new(),
            editing_shortcut: None,
            editing_sys_shortcut: false,
            shortcut_input: String::new(),
            os_shortcut_label,
            status_message,
            sys_state: SystemState::default(),
            sys_index: 0,
            sys_highlight_y: 0.0,
            sys_highlight_anim_gen: 0,
            sys_vol_display: 0.0,
            sys_bright_display: 0.0,
            sys_slider_anim_gen: 0,
            dark_mode_override: None,
            theme_t: None,
            theme_target_dark: None,
            theme_anim_gen: 0,
        };
        this.refresh_results();
        this
    }

    pub fn set_pane(&mut self, pane: ActivePane, window: &mut Window, cx: &mut Context<Self>) {
        self.pane = pane;
        self.recording_hotkey = false;
        self.adding_root = false;
        self.editing_shortcut = None;
        self.editing_sys_shortcut = false;
        self.shortcut_input.clear();
        self.settings_tabs_focused = false;
        self.actions_menu_open = false;
        self.actions_menu_index = 0;
        self.hotkey_manager.set_paused(false);
        if pane == ActivePane::Launcher {
            if let Some(filter) = self.active_filter {
                let still_enabled = match filter {
                    ActivePluginFilter::Apps => self.config.apps_enabled,
                    ActivePluginFilter::Files => self.config.files_enabled,
                    ActivePluginFilter::Calc => self.config.calc_enabled,
                };
                if !still_enabled {
                    self.active_filter = None;
                }
            }
            self.refresh_results();
            self.highlight_y = self.selected_index as f32 * LAUNCHER_ROW_HEIGHT;
            self.highlight_anim_gen += 1;
            self.restart_marquee(cx);
        } else if pane == ActivePane::SystemControls {
            self.sys_state = read_system_state();
            self.sys_vol_display = self.sys_state.volume as f32;
            self.sys_bright_display = self.sys_state.brightness.unwrap_or(0) as f32;
            self.sys_index = 0;
            self.sys_highlight_y = 0.0;
            self.sys_highlight_anim_gen = self.sys_highlight_anim_gen.wrapping_add(1);
            self.sys_slider_anim_gen = self.sys_slider_anim_gen.wrapping_add(1);
        } else {
            self.settings_highlight_y = settings_row_top(self.settings_index);
            self.settings_highlight_anim_gen += 1;
        }
        self.animate_window_height(window, cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn switch_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.settings_tab == tab {
            return;
        }
        self.settings_tab = tab;
        self.settings_index = 0;
        self.recording_hotkey = false;
        self.adding_root = false;
        self.editing_shortcut = None;
        self.shortcut_input.clear();
        self.hotkey_manager.set_paused(false);
        self.settings_scroll.scroll_to_item(0);
        self.settings_highlight_y = settings_row_top(0);
        self.settings_highlight_anim_gen = self.settings_highlight_anim_gen.wrapping_add(1);
        cx.notify();
    }

    fn active_filter_shortcut(&self, filter: ActivePluginFilter) -> &str {
        match filter {
            ActivePluginFilter::Apps => &self.config.apps_shortcut,
            ActivePluginFilter::Files => &self.config.files_shortcut,
            ActivePluginFilter::Calc => &self.config.calc_shortcut,
        }
    }

    fn match_plugin_shortcut(&self, text: &str) -> Option<ActivePluginFilter> {
        let needle = text.trim();
        if needle.is_empty() {
            return None;
        }
        if self.config.apps_enabled {
            let shortcut = self.config.apps_shortcut.trim();
            if !shortcut.is_empty() && needle.eq_ignore_ascii_case(shortcut) {
                return Some(ActivePluginFilter::Apps);
            }
        }
        if self.config.files_enabled {
            let shortcut = self.config.files_shortcut.trim();
            if !shortcut.is_empty() && needle.eq_ignore_ascii_case(shortcut) {
                return Some(ActivePluginFilter::Files);
            }
        }
        if self.config.calc_enabled {
            let shortcut = self.config.calc_shortcut.trim();
            if !shortcut.is_empty() && needle.eq_ignore_ascii_case(shortcut) {
                return Some(ActivePluginFilter::Calc);
            }
        }
        None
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
            ActivePane::SystemControls => {
                // Header (52) + label (22) + 6 rows (6*44=264) + padding (12) + footer (54) = 404
                (Theme::SEARCH_BAR_HEIGHT + 22.0 + 6.0 * 44.0 + 12.0 + 54.0)
                    .min(Theme::WINDOW_HEIGHT)
            }
            ActivePane::Launcher => {
                // Footer bar is pt(6) + pill(36) + pb(10) = 52px, plus ~2px outer border.
                const FOOTER_HEIGHT: f32 = 54.0;
                const SECTION_LABEL_HEIGHT: f32 = 22.0;
                if self.active_filter.is_none() && self.query.trim().is_empty() {
                    Theme::SEARCH_BAR_HEIGHT
                } else if self.results.is_empty() {
                    Theme::SEARCH_BAR_HEIGHT + SECTION_LABEL_HEIGHT + 56.0 + FOOTER_HEIGHT
                } else {
                    let visible_rows = self.results.len().clamp(1, 8) as f32;
                    (Theme::SEARCH_BAR_HEIGHT
                        + SECTION_LABEL_HEIGHT
                        + visible_rows * LAUNCHER_ROW_HEIGHT
                        + 6.0
                        + FOOTER_HEIGHT)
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
        let filter = self.active_filter;
        if filter == Some(ActivePluginFilter::Calc) {
            self.results = self.calc_provider.search_explicit(&q);
        } else {
            let apps_enabled = self.config.apps_enabled;
            let files_enabled = self.config.files_enabled;
            let calc_enabled = self.config.calc_enabled;
            let sys_enabled = self.config.sys_enabled;
            self.results = self.registry.search_filtered(&q, |id| match filter {
                Some(f) => id == f.provider_id(),
                None => {
                    (id != "apps" || apps_enabled)
                        && (id != "files" || files_enabled)
                        && (id != "calc" || calc_enabled)
                        && (id != "sys" || sys_enabled)
                }
            });
        }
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
                cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
                self.status_message = Some("Copied path to clipboard".into());
                cx.notify();
            }
            Action::CopyResult(text) => {
                self.status_message = Some(format!("Copied {text} to clipboard"));
                cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
                cx.notify();
            }
            Action::SystemControl(cmd) => {
                if let glimmer_core::SystemCommand::SetDarkMode(on) = cmd {
                    self.dark_mode_override = Some(on);
                } else if cmd == glimmer_core::SystemCommand::ToggleDarkMode {
                    let next = !self
                        .dark_mode_override
                        .unwrap_or(self.sys_state.dark_mode);
                    self.dark_mode_override = Some(next);
                }
                match apply_command(cmd) {
                    Ok(msg) => {
                        self.status_message = Some(msg);
                        if self.pane == ActivePane::SystemControls {
                            self.sys_state = read_system_state();
                            self.animate_sys_sliders(cx);
                        }
                    }
                    Err(err) => {
                        warn!("System control failed: {err}");
                        self.status_message = Some(err);
                    }
                }
                cx.notify();
            }
            Action::OpenSystemControls => {
                self.query.clear();
                self.query_cursor = 0;
                self.active_filter = None;
                self.set_pane(ActivePane::SystemControls, window, cx);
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
            ActivePane::SystemControls => self.handle_sys_key(key, mods, window, cx),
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
                    self.restart_marquee(cx);
                    cx.notify();
                }
            }
            "down" => {
                if !self.results.is_empty() {
                    self.selected_index = (self.selected_index + 1) % self.results.len();
                    self.launcher_scroll
                        .scroll_to_item(self.selected_index, ScrollStrategy::Nearest);
                    self.animate_launcher_highlight(cx);
                    self.restart_marquee(cx);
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
                        .find(|a| matches!(a, Action::CopyToClipboard(_) | Action::CopyResult(_)))
                        .cloned()
                {
                    self.execute_action(act, window, cx);
                }
            }
            "v" if mods.control || mods.platform => {
                if let Some(text) = cx
                    .read_clipboard(ClipboardKind::Standard)
                    .and_then(|item| item.text())
                {
                    let sanitized: String = text
                        .chars()
                        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
                        .filter(|c| !c.is_control())
                        .collect();
                    if !sanitized.is_empty() {
                        let pos = self.query_cursor.min(self.query.len());
                        self.query.insert_str(pos, &sanitized);
                        self.query_cursor = pos + sanitized.len();
                        self.selected_index = 0;
                        self.snap_launcher_highlight();
                        self.refresh_results();
                        self.restart_marquee(cx);
                        self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                        self.animate_window_height(window, cx);
                        cx.notify();
                    }
                }
            }
            "c" if (mods.control || mods.platform) && !self.query.is_empty() => {
                cx.write_clipboard(
                    ClipboardKind::Standard,
                    ClipboardItem::new_string(self.query.clone()),
                );
                self.status_message = Some("Copied query to clipboard".into());
                cx.notify();
            }
            "x" if (mods.control || mods.platform) && !self.query.is_empty() => {
                cx.write_clipboard(
                    ClipboardKind::Standard,
                    ClipboardItem::new_string(self.query.clone()),
                );
                self.query.clear();
                self.query_cursor = 0;
                self.selected_index = 0;
                self.snap_launcher_highlight();
                self.refresh_results();
                self.restart_marquee(cx);
                self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                self.animate_window_height(window, cx);
                cx.notify();
            }
            "left" => {
                if self.query_cursor > 0 {
                    self.query_cursor = if mods.control {
                        self.prev_word_boundary(self.query_cursor)
                    } else {
                        self.prev_char_boundary(self.query_cursor)
                    };
                    cx.notify();
                }
            }
            "right" => {
                if self.query_cursor < self.query.len() {
                    self.query_cursor = if mods.control {
                        self.next_word_boundary(self.query_cursor)
                    } else {
                        self.next_char_boundary(self.query_cursor)
                    };
                    cx.notify();
                }
            }
            "home" => {
                if self.query_cursor != 0 {
                    self.query_cursor = 0;
                    cx.notify();
                }
            }
            "end" => {
                if self.query_cursor != self.query.len() {
                    self.query_cursor = self.query.len();
                    cx.notify();
                }
            }
            "backspace" => {
                let mut changed = false;
                if self.query.is_empty() && self.active_filter.is_some() {
                    self.active_filter = None;
                    changed = true;
                } else if self.query_cursor > 0 {
                    let start = if mods.control {
                        self.prev_word_boundary(self.query_cursor)
                    } else {
                        self.prev_char_boundary(self.query_cursor)
                    };
                    self.query.drain(start..self.query_cursor);
                    self.query_cursor = start;
                    changed = true;
                }
                if changed {
                    self.selected_index = 0;
                    self.snap_launcher_highlight();
                    self.refresh_results();
                    self.restart_marquee(cx);
                    self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                    self.animate_window_height(window, cx);
                    cx.notify();
                }
            }
            "delete" => {
                if self.query_cursor < self.query.len() {
                    let end = if mods.control {
                        self.next_word_boundary(self.query_cursor)
                    } else {
                        self.next_char_boundary(self.query_cursor)
                    };
                    self.query.drain(self.query_cursor..end);
                    self.selected_index = 0;
                    self.snap_launcher_highlight();
                    self.refresh_results();
                    self.restart_marquee(cx);
                    self.launcher_scroll.scroll_to_item(0, ScrollStrategy::Top);
                    self.animate_window_height(window, cx);
                    cx.notify();
                }
            }
            _ => {
                if !mods.control && !mods.alt && !mods.platform {
                    let typed = event
                        .keystroke
                        .key_char
                        .as_deref()
                        .filter(|ch| !ch.is_empty() && !ch.chars().any(|c| c.is_control()))
                        .or_else(|| {
                            if key == "space" {
                                Some(" ")
                            } else if key.len() == 1 {
                                Some(key)
                            } else {
                                None
                            }
                        });
                    if let Some(ch) = typed {
                        if ch == " "
                            && self.active_filter.is_none()
                            && self.query_cursor == self.query.len()
                            && self.config.sys_enabled
                            && !self.config.sys_shortcut.trim().is_empty()
                            && self
                                .query
                                .trim()
                                .eq_ignore_ascii_case(self.config.sys_shortcut.trim())
                        {
                            self.query.clear();
                            self.query_cursor = 0;
                            self.set_pane(ActivePane::SystemControls, window, cx);
                            return;
                        }
                        if ch == " "
                            && self.active_filter.is_none()
                            && self.query_cursor == self.query.len()
                            && let Some(filter) = self.match_plugin_shortcut(&self.query)
                        {
                            self.active_filter = Some(filter);
                            self.query.clear();
                            self.query_cursor = 0;
                        } else {
                            let pos = self.query_cursor.min(self.query.len());
                            self.query.insert_str(pos, ch);
                            self.query_cursor = pos + ch.len();
                        }
                        self.selected_index = 0;
                        self.snap_launcher_highlight();
                        self.refresh_results();
                        self.restart_marquee(cx);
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

        if self.editing_sys_shortcut {
            match key {
                "escape" => {
                    self.editing_sys_shortcut = false;
                    self.shortcut_input.clear();
                    self.status_message = Some("Shortcut editing cancelled".into());
                    cx.notify();
                }
                "enter" => {
                    let trimmed = self.shortcut_input.trim().to_lowercase();
                    if trimmed.is_empty() {
                        self.status_message = Some("Shortcut cannot be empty".into());
                    } else {
                        self.config.sys_shortcut = trimmed.clone();
                        self.status_message =
                            Some(format!("System controls shortcut set to \"{trimmed}\""));
                        self.save_config();
                        self.editing_sys_shortcut = false;
                        self.shortcut_input.clear();
                    }
                    cx.notify();
                }
                "backspace" => {
                    self.shortcut_input.pop();
                    cx.notify();
                }
                "space" => {}
                _ => {
                    if !mods.control && !mods.alt && !mods.platform {
                        if let Some(ch) = event.keystroke.key_char.as_deref() {
                            if !ch.is_empty()
                                && !ch.chars().any(|c| c.is_control() || c.is_whitespace())
                            {
                                self.shortcut_input.push_str(ch);
                                cx.notify();
                            }
                        } else if key.len() == 1 && !key.chars().any(|c| c.is_whitespace()) {
                            self.shortcut_input.push_str(key);
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }

        if let Some(filter) = self.editing_shortcut {
            match key {
                "escape" => {
                    self.editing_shortcut = None;
                    self.shortcut_input.clear();
                    self.status_message = Some("Shortcut editing cancelled".into());
                    cx.notify();
                }
                "enter" => {
                    let trimmed = self.shortcut_input.trim().to_lowercase();
                    if trimmed.is_empty() {
                        self.status_message = Some("Shortcut cannot be empty".into());
                    } else {
                        match filter {
                            ActivePluginFilter::Apps => {
                                self.config.apps_shortcut = trimmed.clone();
                                self.status_message =
                                    Some(format!("App search shortcut set to \"{trimmed}\""));
                            }
                            ActivePluginFilter::Files => {
                                self.config.files_shortcut = trimmed.clone();
                                self.status_message =
                                    Some(format!("File search shortcut set to \"{trimmed}\""));
                            }
                            ActivePluginFilter::Calc => {
                                self.config.calc_shortcut = trimmed.clone();
                                self.status_message =
                                    Some(format!("Calculator shortcut set to \"{trimmed}\""));
                            }
                        }
                        self.save_config();
                        self.editing_shortcut = None;
                        self.shortcut_input.clear();
                    }
                    cx.notify();
                }
                "backspace" => {
                    self.shortcut_input.pop();
                    cx.notify();
                }
                "space" => {}
                _ => {
                    if !mods.control && !mods.alt && !mods.platform {
                        if let Some(ch) = event.keystroke.key_char.as_deref() {
                            if !ch.is_empty()
                                && !ch.chars().any(|c| c.is_control() || c.is_whitespace())
                            {
                                self.shortcut_input.push_str(ch);
                                cx.notify();
                            }
                        } else if key.len() == 1 && !key.chars().any(|c| c.is_whitespace()) {
                            self.shortcut_input.push_str(key);
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }

        let rows = SettingsRow::for_tab(self.settings_tab);
        if key == "tab" {
            self.switch_settings_tab(self.settings_tab.toggle(), cx);
            return;
        }

        if self.settings_tabs_focused {
            match key {
                "escape" => {
                    self.set_pane(ActivePane::Launcher, window, cx);
                }
                "left" | "right" => {
                    self.switch_settings_tab(self.settings_tab.toggle(), cx);
                }
                "down" | "enter" | "space" => {
                    self.settings_tabs_focused = false;
                    self.settings_index = 0;
                    self.settings_scroll.scroll_to_item(0);
                    self.animate_settings_highlight(cx);
                    cx.notify();
                }
                "up" => {
                    self.settings_tabs_focused = false;
                    self.settings_index = rows.len() - 1;
                    self.settings_scroll.scroll_to_item(self.settings_index);
                    self.animate_settings_highlight(cx);
                    cx.notify();
                }
                _ => {}
            }
            return;
        }

        match key {
            "escape" => {
                self.set_pane(ActivePane::Launcher, window, cx);
            }
            "up" => {
                if self.settings_index == 0 {
                    self.settings_tabs_focused = true;
                    cx.notify();
                } else {
                    self.settings_index -= 1;
                    self.settings_scroll.scroll_to_item(self.settings_index);
                    self.animate_settings_highlight(cx);
                    cx.notify();
                }
            }
            "down" => {
                self.settings_index = (self.settings_index + 1) % rows.len();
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
                    SettingsRow::AppSearch => {
                        self.start_editing_shortcut(ActivePluginFilter::Apps, cx);
                    }
                    SettingsRow::FileSearch => {
                        self.start_editing_shortcut(ActivePluginFilter::Files, cx);
                    }
                    SettingsRow::Calculator => {
                        self.start_editing_shortcut(ActivePluginFilter::Calc, cx);
                    }
                    SettingsRow::SystemControls => {
                        self.editing_sys_shortcut = true;
                        self.shortcut_input = self.config.sys_shortcut.clone();
                        self.status_message =
                            Some("Type shortcut keyword (Enter to save, Esc to cancel)".into());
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
                    SettingsRow::AppSearch => {
                        self.start_editing_shortcut(ActivePluginFilter::Apps, cx);
                    }
                    SettingsRow::FileSearch => {
                        self.start_editing_shortcut(ActivePluginFilter::Files, cx);
                    }
                    SettingsRow::Calculator => {
                        self.start_editing_shortcut(ActivePluginFilter::Calc, cx);
                    }
                    SettingsRow::SystemControls => {
                        self.editing_sys_shortcut = true;
                        self.shortcut_input = self.config.sys_shortcut.clone();
                        self.status_message =
                            Some("Type shortcut keyword (Enter to save, Esc to cancel)".into());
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
                #[cfg(not(target_os = "windows"))]
                if self.config.blur {
                    window.set_background_appearance(WindowBackgroundAppearance::Blurred);
                    self.blur_appearance_active = true;
                }
                self.animate_blur(cx);
                #[cfg(not(target_os = "windows"))]
                {
                    let target_h = if self.config.blur {
                        self.window_height
                            .clamp(Theme::SEARCH_BAR_HEIGHT, Theme::WINDOW_HEIGHT)
                    } else {
                        Theme::WINDOW_HEIGHT
                    };
                    window.resize(gpui::size(px(Theme::WINDOW_WIDTH), px(target_h)));
                }
                self.status_message = Some(if self.config.blur {
                    #[cfg(target_os = "windows")]
                    {
                        if self.backdrop.is_some() {
                            "Blur enabled (snapshot backdrop)".into()
                        } else {
                            "Blur enabled (reopen launcher to capture backdrop)".into()
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        "Blur enabled (depends on OS compositor)".into()
                    }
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
            SettingsRow::AppSearch => {
                self.config.apps_enabled = !self.config.apps_enabled;
                if !self.config.apps_enabled && self.active_filter == Some(ActivePluginFilter::Apps)
                {
                    self.active_filter = None;
                }
                self.status_message = Some(if self.config.apps_enabled {
                    "App search enabled".into()
                } else {
                    "App search disabled".into()
                });
                self.save_config();
                cx.notify();
            }
            SettingsRow::FileSearch => {
                self.config.files_enabled = !self.config.files_enabled;
                if !self.config.files_enabled
                    && self.active_filter == Some(ActivePluginFilter::Files)
                {
                    self.active_filter = None;
                }
                self.status_message = Some(if self.config.files_enabled {
                    "File search enabled".into()
                } else {
                    "File search disabled".into()
                });
                self.save_config();
                cx.notify();
            }
            SettingsRow::Calculator => {
                self.config.calc_enabled = !self.config.calc_enabled;
                if !self.config.calc_enabled
                    && self.active_filter == Some(ActivePluginFilter::Calc)
                {
                    self.active_filter = None;
                }
                self.status_message = Some(if self.config.calc_enabled {
                    "Calculator enabled".into()
                } else {
                    "Calculator disabled".into()
                });
                self.save_config();
                cx.notify();
            }
            SettingsRow::SystemControls => {
                self.config.sys_enabled = !self.config.sys_enabled;
                self.status_message = Some(if self.config.sys_enabled {
                    "System controls enabled".into()
                } else {
                    "System controls disabled".into()
                });
                self.save_config();
                cx.notify();
            }
            SettingsRow::Back => {
                self.set_pane(ActivePane::Launcher, window, cx);
            }
        }
    }

    fn start_editing_shortcut(&mut self, filter: ActivePluginFilter, cx: &mut Context<Self>) {
        self.editing_shortcut = Some(filter);
        self.shortcut_input = self.active_filter_shortcut(filter).to_string();
        self.status_message = Some("Type shortcut keyword (Enter to save, Esc to cancel)".into());
        cx.notify();
    }

    fn restart_marquee(&mut self, cx: &mut Context<Self>) {
        self.marquee_offset = 0.0;
        self.marquee_anim_gen = self.marquee_anim_gen.wrapping_add(1);
        let anim_gen = self.marquee_anim_gen;

        let overflow = self
            .results
            .get(self.selected_index)
            .map(estimate_subtitle_overflow)
            .unwrap_or(0.0);
        if overflow <= 4.0 {
            return;
        }
        // Add a little breathing room so the last characters fully clear the right fade.
        let max_scroll = overflow + 18.0;

        cx.spawn(async move |this, cx| {
            // Phase 0: initial hold, Phase 1: scroll left, Phase 2: hold end, Phase 3: scroll back
            let mut phase: u8 = 0;
            let mut hold_ms: u64 = 900;
            let mut offset: f32 = 0.0;

            loop {
                let tick_ms = if phase == 0 || phase == 2 {
                    hold_ms
                } else {
                    16
                };
                cx.background_executor()
                    .timer(Duration::from_millis(tick_ms))
                    .await;

                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.marquee_anim_gen != anim_gen || root.pane != ActivePane::Launcher {
                            return false;
                        }
                        match phase {
                            0 => {
                                phase = 1;
                            }
                            1 => {
                                offset += 0.68; // ~42 px/s
                                if offset >= max_scroll {
                                    offset = max_scroll;
                                    phase = 2;
                                    hold_ms = 1100;
                                }
                                root.marquee_offset = offset;
                                cx.notify();
                            }
                            2 => {
                                phase = 3;
                            }
                            _ => {
                                offset -= 2.2; // snappy return to start
                                if offset <= 0.0 {
                                    offset = 0.0;
                                    phase = 0;
                                    hold_ms = 900;
                                }
                                root.marquee_offset = offset;
                                cx.notify();
                            }
                        }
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

    fn prev_char_boundary(&self, pos: usize) -> usize {
        let mut p = pos.min(self.query.len());
        while p > 0 {
            p -= 1;
            if self.query.is_char_boundary(p) {
                return p;
            }
        }
        0
    }

    fn next_char_boundary(&self, pos: usize) -> usize {
        let len = self.query.len();
        let mut p = pos.min(len);
        while p < len {
            p += 1;
            if self.query.is_char_boundary(p) {
                return p;
            }
        }
        len
    }

    fn prev_word_boundary(&self, pos: usize) -> usize {
        let before = &self.query[..pos.min(self.query.len())];
        let trimmed_end = before.trim_end_matches(|c: char| c.is_whitespace()).len();
        before[..trimmed_end]
            .rfind(|c: char| c.is_whitespace())
            .map(|i| i + before[i..].chars().next().map_or(1, char::len_utf8))
            .unwrap_or(0)
    }

    fn next_word_boundary(&self, pos: usize) -> usize {
        let start = pos.min(self.query.len());
        let after = &self.query[start..];
        let skipped_ws = after
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(after.len());
        let rest = &after[skipped_ws..];
        let word_len = rest
            .find(|c: char| c.is_whitespace())
            .unwrap_or(rest.len());
        start + skipped_ws + word_len
    }

    fn render_launcher(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.results.len();
        let _ = (self.files_provider.is_indexing(), self.files_provider.indexed_count());
        let selected_index = self.selected_index;
        let view = cx.entity().clone();

        let query_display = if let Some(filter) = self.active_filter {
            let chip_label = self.active_filter_shortcut(filter).to_string();
            let chip = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .px(px(8.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .squircle()
                .bg(rgb(filter.accent_bg()))
                .text_size(px(14.0))
                .text_color(rgb(Theme::ICON_TEXT))
                .child(chip_label);

            if self.query.is_empty() {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(chip)
                    .child(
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
                                    .child(filter.placeholder()),
                            ),
                    )
            } else {
                let cursor = self.query_cursor.min(self.query.len());
                let (before, after) = self.query.split_at(cursor);
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(chip)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .text_color(rgb(palette.text_primary))
                                    .child(before.to_string()),
                            )
                            .child(
                                div()
                                    .w(px(1.5))
                                    .h(px(18.0))
                                    .bg(rgb(palette.text_secondary))
                                    .rounded(px(1.0)),
                            )
                            .child(
                                div()
                                    .text_color(rgb(palette.text_primary))
                                    .child(after.to_string()),
                            ),
                    )
            }
        } else if self.query.is_empty() {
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
            let cursor = self.query_cursor.min(self.query.len());
            let (before, after) = self.query.split_at(cursor);
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .text_color(rgb(palette.text_primary))
                        .child(before.to_string()),
                )
                .child(
                    div()
                        .w(px(1.5))
                        .h(px(18.0))
                        .bg(rgb(palette.text_secondary))
                        .rounded(px(1.0)),
                )
                .child(
                    div()
                        .text_color(rgb(palette.text_primary))
                        .child(after.to_string()),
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
            let marquee_offset = self.marquee_offset;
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
                            ItemIcon::Command("cmd:calc") => {
                                (GlimmerAssets::CALCULATOR, Theme::ICON_CALC_BG, "Calc", None)
                            }
                            ItemIcon::Command("cmd:sys") => {
                                (GlimmerAssets::SLIDERS, Theme::ICON_SYS_BG, "System", None)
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
                                            .flex_1()
                                            .items_center()
                                            .gap(px(8.0))
                                            .min_w_0()
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .whitespace_nowrap()
                                                    .text_size(px(if item.provider_id == "calc" {
                                                        16.5
                                                    } else {
                                                        13.0
                                                    }))
                                                    .font_weight(if item.provider_id == "calc" {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(item.title.clone()),
                                            )
                                            .child({
                                                let overflow = estimate_subtitle_overflow(item);
                                                let is_overflowing = overflow > 4.0;
                                                let max_scroll = overflow + 18.0;
                                                let scroll_x = if is_selected && is_overflowing {
                                                    marquee_offset.clamp(0.0, max_scroll)
                                                } else {
                                                    0.0
                                                };
                                                let fade_left = if is_selected
                                                    && is_overflowing
                                                    && scroll_x > 1.0
                                                {
                                                    px(16.0)
                                                } else {
                                                    px(0.0)
                                                };
                                                let fade_right = if is_overflowing
                                                    && (!is_selected || scroll_x < max_scroll - 1.0)
                                                {
                                                    px(28.0)
                                                } else {
                                                    px(0.0)
                                                };
                                                let mut sub_viewport = div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden();
                                                if is_overflowing {
                                                    sub_viewport =
                                                        sub_viewport.fade_sides(fade_left, fade_right);
                                                }
                                                sub_viewport.child(
                                                    div()
                                                        .relative()
                                                        .left(px(-scroll_x))
                                                        .whitespace_nowrap()
                                                        .text_size(px(12.0))
                                                        .text_color(rgb(palette.text_secondary))
                                                        .child(item.subtitle.clone()),
                                                )
                                            }),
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
                .child(match self.active_filter {
                    Some(ActivePluginFilter::Apps) => {
                        if self.query.is_empty() {
                            "Start typing to search apps..."
                        } else {
                            "No matching apps"
                        }
                    }
                    Some(ActivePluginFilter::Files) => {
                        if self.query.is_empty() {
                            "Start typing to search files..."
                        } else {
                            "No matching files"
                        }
                    }
                    Some(ActivePluginFilter::Calc) => {
                        if self.query.is_empty() {
                            "Enter a math expression (e.g. 2 + 2, sqrt(81), 15%)"
                        } else {
                            "Could not evaluate expression"
                        }
                    }
                    None => {
                        if self.query.is_empty() {
                            "Start typing to search files..."
                        } else {
                            "No matching files or commands"
                        }
                    }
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

        let show_results = self.active_filter.is_some() || !self.query.trim().is_empty();
        let section_label = self
            .active_filter
            .map(|f| f.section_label())
            .unwrap_or("Results");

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
                        .child(section_label),
                )
                // Results list (relative viewport with smooth sliding highlight pill and native alpha fade)
                .child({
                    let mut container = div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(LAUNCHER_ROW_HEIGHT + 6.0))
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
                        Action::CopyResult(_)
                        | Action::SystemControl(_)
                        | Action::OpenSystemControls => &["↵"],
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
        let rows = SettingsRow::for_tab(self.settings_tab);
        let active_idx = self.settings_index;
        let tabs_focused = self.settings_tabs_focused;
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

        let apps_shortcut_value = if self.editing_shortcut == Some(ActivePluginFilter::Apps) {
            format!("{}_", self.shortcut_input)
        } else {
            self.config.apps_shortcut.clone()
        };
        let files_shortcut_value = if self.editing_shortcut == Some(ActivePluginFilter::Files) {
            format!("{}_", self.shortcut_input)
        } else {
            self.config.files_shortcut.clone()
        };
        let calc_shortcut_value = if self.editing_shortcut == Some(ActivePluginFilter::Calc) {
            format!("{}_", self.shortcut_input)
        } else {
            self.config.calc_shortcut.clone()
        };
        let sys_shortcut_value = if self.editing_sys_shortcut {
            format!("{}_", self.shortcut_input)
        } else {
            self.config.sys_shortcut.clone()
        };

        let mut list_container = div()
            .id("glimmer-settings-scroll")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.settings_scroll)
            .gap(px(SETTINGS_ROW_GAP))
            .px(px(SETTINGS_LIST_PAD_X));

        for (ix, row) in rows.iter().copied().enumerate() {
            let focused = !tabs_focused && ix == active_idx;
            let (title, subtitle, value) = match row {
                SettingsRow::Hotkey => (
                    "Launch Hotkey".to_string(),
                    self.hotkey_manager.backend_label().to_string(),
                    hotkey_value.clone(),
                ),
                SettingsRow::ConfigureOsShortcut => (
                    "Configure Global Shortcut".to_string(),
                    "Open the desktop's native GlobalShortcuts portal dialog".to_string(),
                    "Press ↵".into(),
                ),
                SettingsRow::SearchRoots => (
                    "Search Roots".to_string(),
                    "Press ↵ to add a directory, Backspace to remove last".to_string(),
                    roots_label.clone(),
                ),
                SettingsRow::ShowHidden => (
                    "Show Hidden Files".to_string(),
                    "Include dotfiles when scanning search roots".to_string(),
                    if self.config.show_hidden {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::MaxResults => (
                    "Max Results".to_string(),
                    "Use ← / → or ↵ to adjust result limit".to_string(),
                    self.config.max_results.to_string(),
                ),
                SettingsRow::StartInTray => (
                    "Start Minimized to Tray".to_string(),
                    "Keep Glimmer hidden in the system tray on startup".to_string(),
                    if self.config.start_in_tray {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::Blur => (
                    "Blur".to_string(),
                    "Use translucent window background blur".to_string(),
                    if self.config.blur {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::Theme => (
                    "Theme".to_string(),
                    "Use ← / → or ↵ to switch System / Light / Dark".to_string(),
                    self.config.theme.label().into(),
                ),
                SettingsRow::AppSearch => (
                    "App Search".to_string(),
                    format!(
                        "Type \"{}\" + Space to filter · ↵ Toggle · ←/→ Edit shortcut",
                        self.config.apps_shortcut
                    ),
                    if self.config.apps_enabled {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::FileSearch => (
                    "File Search".to_string(),
                    format!(
                        "Type \"{}\" + Space to filter · ↵ Toggle · ←/→ Edit shortcut",
                        self.config.files_shortcut
                    ),
                    if self.config.files_enabled {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::Calculator => (
                    "Calculator".to_string(),
                    format!(
                        "Type expressions directly or \"{}\" + Space · ↵ Toggle · ←/→ Edit shortcut",
                        self.config.calc_shortcut
                    ),
                    if self.config.calc_enabled {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::SystemControls => (
                    "System Controls".to_string(),
                    format!(
                        "Type \"{}\" + Space or commands like \"set vol 20\" · ↵ Toggle · ←/→ Edit shortcut",
                        self.config.sys_shortcut
                    ),
                    if self.config.sys_enabled {
                        "ON".into()
                    } else {
                        "OFF".into()
                    },
                ),
                SettingsRow::Back => (
                    "Back to Launcher".to_string(),
                    "Or press Esc at any time".to_string(),
                    "←".into(),
                ),
            };

            let badge_bg = rgba(lerp_rgb_to_rgba(
                palette.bg_keycap,
                palette.bg_keycap_blur,
                self.blur_t,
            ));
            let badge_text = if focused {
                rgb(palette.text_primary)
            } else {
                rgb(palette.text_secondary)
            };

            let right_controls = match row {
                SettingsRow::AppSearch | SettingsRow::FileSearch | SettingsRow::Calculator => {
                    let filter = match row {
                        SettingsRow::AppSearch => ActivePluginFilter::Apps,
                        SettingsRow::FileSearch => ActivePluginFilter::Files,
                        _ => ActivePluginFilter::Calc,
                    };
                    let is_editing = self.editing_shortcut == Some(filter);
                    let shortcut_text = match filter {
                        ActivePluginFilter::Apps => apps_shortcut_value.clone(),
                        ActivePluginFilter::Files => files_shortcut_value.clone(),
                        ActivePluginFilter::Calc => calc_shortcut_value.clone(),
                    };
                    let view_shortcut = view.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .squircle()
                                .bg(badge_bg)
                                .border_1()
                                .border_color(if is_editing {
                                    rgb(palette.text_secondary).into()
                                } else {
                                    rgba(lerp_rgb_to_rgba(
                                        palette.border_keycap,
                                        palette.border_keycap_blur,
                                        self.blur_t,
                                    ))
                                })
                                .text_size(px(10.5))
                                .text_color(if is_editing || focused {
                                    rgb(palette.text_primary)
                                } else {
                                    rgb(palette.text_secondary)
                                })
                                .cursor_pointer()
                                .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                    cx.stop_propagation();
                                    view_shortcut.update(cx, |this, cx| {
                                        this.settings_tabs_focused = false;
                                        this.settings_index = ix;
                                        this.animate_settings_highlight(cx);
                                        this.start_editing_shortcut(filter, cx);
                                    });
                                })
                                .child(shortcut_text),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .squircle()
                                .bg(badge_bg)
                                .text_size(px(10.5))
                                .text_color(badge_text)
                                .child(value),
                        )
                        .into_any_element()
                }
                SettingsRow::SystemControls => {
                    let is_editing = self.editing_sys_shortcut;
                    let view_shortcut = view.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .squircle()
                                .bg(badge_bg)
                                .border_1()
                                .border_color(if is_editing {
                                    rgb(palette.text_secondary).into()
                                } else {
                                    rgba(lerp_rgb_to_rgba(
                                        palette.border_keycap,
                                        palette.border_keycap_blur,
                                        self.blur_t,
                                    ))
                                })
                                .text_size(px(10.5))
                                .text_color(if is_editing || focused {
                                    rgb(palette.text_primary)
                                } else {
                                    rgb(palette.text_secondary)
                                })
                                .cursor_pointer()
                                .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                                    cx.stop_propagation();
                                    view_shortcut.update(cx, |this, cx| {
                                        this.settings_tabs_focused = false;
                                        this.settings_index = ix;
                                        this.editing_shortcut = None;
                                        this.editing_sys_shortcut = true;
                                        this.shortcut_input = this.config.sys_shortcut.clone();
                                        this.status_message = Some(
                                            "Type shortcut keyword (Enter to save, Esc to cancel)"
                                                .into(),
                                        );
                                        this.animate_settings_highlight(cx);
                                        cx.notify();
                                    });
                                })
                                .child(sys_shortcut_value.clone()),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .squircle()
                                .bg(badge_bg)
                                .text_size(px(10.5))
                                .text_color(badge_text)
                                .child(value),
                        )
                        .into_any_element()
                }
                _ => div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .squircle()
                    .bg(badge_bg)
                    .text_size(px(10.5))
                    .text_color(badge_text)
                    .child(value)
                    .into_any_element(),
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
                    .squircle()
                    .cursor_pointer()
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        view_row.update(cx, |this, cx| {
                            this.settings_tabs_focused = false;
                            this.settings_index = ix;
                            this.animate_settings_highlight(cx);
                            this.activate_settings_row(row, window, cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(0.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(palette.text_primary))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(rgb(palette.text_muted))
                                    .child(subtitle),
                            ),
                    )
                    .child(right_controls),
            );
        }

        let mut tab_bar = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded(px(7.0))
            .squircle()
            .bg(rgba(lerp_rgb_to_rgba(
                palette.bg_keycap,
                palette.bg_keycap_blur,
                self.blur_t,
            )))
            .border_1()
            .border_color(if tabs_focused {
                rgb(palette.text_secondary).into()
            } else {
                rgba(lerp_rgb_to_rgba(
                    palette.border_keycap,
                    palette.border_keycap_blur,
                    self.blur_t,
                ))
            });

        for tab in SettingsTab::all().iter().copied() {
            let is_active = tab == self.settings_tab;
            let tab_view = view.clone();
            let mut tab_el = div()
                .flex()
                .items_center()
                .justify_center()
                .px(px(10.0))
                .h(px(22.0))
                .rounded(px(5.0))
                .squircle()
                .text_size(px(11.5))
                .cursor_pointer()
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
                    tab_view.update(cx, |this, cx| {
                        this.settings_tabs_focused = true;
                        this.switch_settings_tab(tab, cx);
                    });
                })
                .child(tab.label());
            if is_active {
                tab_el = tab_el
                    .bg(rgba(lerp_rgb_to_rgba(
                        palette.bg_row_selected,
                        palette.bg_row_selected_blur,
                        self.blur_t,
                    )))
                    .text_color(rgb(palette.text_primary));
            } else {
                tab_el = tab_el.text_color(rgb(palette.text_secondary));
            }
            tab_bar = tab_bar.child(tab_el);
        }

        let default_hint = if tabs_focused {
            "←→ Switch Tab · ↓ Rows · Tab Switch · Esc Back"
        } else {
            "↑↓ Move · Tab Switch Tab · ↵ / Space Activate"
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            // Header with Settings / Plugins tabs at the top
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .pt(px(10.0))
                    .pb(px(10.0))
                    .child(tab_bar)
                    .child(
                        div()
                            .pr(px(4.0))
                            .text_size(px(10.5))
                            .text_color(rgb(palette.text_muted))
                            .child(SharedString::from(
                                Config::config_path().display().to_string(),
                            )),
                    ),
            )
            // Settings rows (relative viewport with smooth sliding highlight pill and native alpha fade)
            .child({
                let scroll_y = f32::from(self.settings_scroll.offset().y);
                let max_scroll_y = f32::from(self.settings_scroll.max_offset().y);
                let viewport_h = f32::from(self.settings_scroll.bounds().size.height);
                let pill_top = self.settings_highlight_y + scroll_y;
                let remaining_scroll = (max_scroll_y + scroll_y).max(0.0);
                let fade_strength = if max_scroll_y <= 1.0 {
                    0.0
                } else {
                    let rt = (remaining_scroll / 32.0).clamp(0.0, 1.0);
                    rt * rt * (3.0 - 2.0 * rt)
                };
                let highlight_factor = if viewport_h <= 1.0 || tabs_focused {
                    1.0
                } else {
                    let dist_from_bottom = (viewport_h - (pill_top + SETTINGS_ROW_HEIGHT)).max(0.0);
                    let ht = (dist_from_bottom / SETTINGS_ROW_HEIGHT).clamp(0.0, 1.0);
                    ht * ht * (3.0 - 2.0 * ht)
                };
                let fade_bottom = 24.0 * fade_strength * highlight_factor;

                let mut viewport = div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden();

                if !rows.is_empty() && fade_bottom > 0.5 {
                    viewport = viewport.fade_edges(px(0.0), px(fade_bottom));
                }

                if !tabs_focused {
                    viewport = viewport.child(
                        div()
                            .absolute()
                            .top(px(pill_top))
                            .left(px(SETTINGS_LIST_PAD_X))
                            .right(px(SETTINGS_LIST_PAD_X))
                            .h(px(SETTINGS_ROW_HEIGHT))
                            .rounded(px(8.0))
                            .squircle()
                            .bg(rgba(lerp_rgb_to_rgba(
                                palette.bg_row_selected,
                                palette.bg_row_selected_blur,
                                self.blur_t,
                            ))),
                    );
                }

                viewport.child(list_container)
            })
            // Footer
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .pt(px(10.0))
                    .pb(px(10.0))
                    .child(
                        div()
                            .pl(px(4.0))
                            .text_size(px(11.0))
                            .text_color(rgb(palette.text_muted))
                            .child(
                                self.status_message
                                    .clone()
                                    .unwrap_or_else(|| default_hint.into()),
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
                                .px(px(14.0))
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

impl GlimmerRoot {
    fn handle_sys_key(
        &mut self,
        key: &str,
        mods: &gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = SysRow::ALL;
        let step: i16 = if mods.shift { 1 } else { 5 };
        match key {
            "escape" => {
                self.set_pane(ActivePane::Launcher, window, cx);
            }
            "up" => {
                self.sys_index = if self.sys_index == 0 {
                    rows.len() - 1
                } else {
                    self.sys_index - 1
                };
                self.animate_sys_highlight(cx);
                cx.notify();
            }
            "down" => {
                self.sys_index = (self.sys_index + 1) % rows.len();
                self.animate_sys_highlight(cx);
                cx.notify();
            }
            "left" => match rows[self.sys_index] {
                SysRow::Volume => {
                    let next = (self.sys_state.volume as i16 - step).clamp(0, 100) as u8;
                    self.run_sys_cmd(glimmer_core::SystemCommand::SetVolume(next), cx);
                }
                SysRow::Brightness => {
                    if let Some(cur) = self.sys_state.brightness {
                        let next = (cur as i16 - step).clamp(0, 100) as u8;
                        self.run_sys_cmd(glimmer_core::SystemCommand::SetBrightness(next), cx);
                    }
                }
                _ => {}
            },
            "right" => match rows[self.sys_index] {
                SysRow::Volume => {
                    let next = (self.sys_state.volume as i16 + step).clamp(0, 100) as u8;
                    self.run_sys_cmd(glimmer_core::SystemCommand::SetVolume(next), cx);
                }
                SysRow::Brightness => {
                    if let Some(cur) = self.sys_state.brightness {
                        let next = (cur as i16 + step).clamp(0, 100) as u8;
                        self.run_sys_cmd(glimmer_core::SystemCommand::SetBrightness(next), cx);
                    }
                }
                _ => {}
            },
            "enter" | "space" => match rows[self.sys_index] {
                SysRow::Volume => {
                    self.run_sys_cmd(glimmer_core::SystemCommand::ToggleMute, cx);
                }
                SysRow::Brightness => {}
                SysRow::Wifi => {
                    let next = !self.sys_state.wifi.unwrap_or(false);
                    self.run_sys_cmd(glimmer_core::SystemCommand::SetWifi(next), cx);
                }
                SysRow::Bluetooth => {
                    let next = !self.sys_state.bluetooth.unwrap_or(false);
                    self.run_sys_cmd(glimmer_core::SystemCommand::SetBluetooth(next), cx);
                }
                SysRow::DarkMode => {
                    let next = !self.sys_state.dark_mode;
                    self.run_sys_cmd(glimmer_core::SystemCommand::SetDarkMode(next), cx);
                }
                SysRow::Back => {
                    self.set_pane(ActivePane::Launcher, window, cx);
                }
            },
            _ => {}
        }
    }

    fn animate_theme(&mut self, target_dark: bool, cx: &mut Context<Self>) {
        self.theme_target_dark = Some(target_dark);
        let target = if target_dark { 1.0_f32 } else { 0.0_f32 };
        let current = self.theme_t.unwrap_or(target);
        if (target - current).abs() < 0.005 {
            self.theme_t = Some(target);
            self.theme_anim_gen = self.theme_anim_gen.wrapping_add(1);
            return;
        }
        self.theme_t = Some(current);
        self.theme_anim_gen = self.theme_anim_gen.wrapping_add(1);
        let my_gen = self.theme_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.theme_anim_gen != my_gen {
                            return false;
                        }
                        let cur = root.theme_t.unwrap_or(target);
                        let diff = target - cur;
                        if diff.abs() < 0.005 {
                            root.theme_t = Some(target);
                            cx.notify();
                            return false;
                        }
                        root.theme_t = Some(cur + diff * 0.20);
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

    fn animate_sys_highlight(&mut self, cx: &mut Context<Self>) {
        const SYS_ROW_STEP: f32 = 44.0; // h(42) + gap(2)
        let target_y = self.sys_index as f32 * SYS_ROW_STEP;
        if (target_y - self.sys_highlight_y).abs() < 0.35 {
            self.sys_highlight_y = target_y;
            self.sys_highlight_anim_gen = self.sys_highlight_anim_gen.wrapping_add(1);
            return;
        }
        self.sys_highlight_anim_gen = self.sys_highlight_anim_gen.wrapping_add(1);
        let my_gen = self.sys_highlight_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.sys_highlight_anim_gen != my_gen {
                            return false;
                        }
                        let target = root.sys_index as f32 * SYS_ROW_STEP;
                        let diff = target - root.sys_highlight_y;
                        if diff.abs() < 0.35 {
                            root.sys_highlight_y = target;
                            cx.notify();
                            return false;
                        }
                        root.sys_highlight_y += diff * 0.28;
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

    fn animate_sys_sliders(&mut self, cx: &mut Context<Self>) {
        self.sys_slider_anim_gen = self.sys_slider_anim_gen.wrapping_add(1);
        let my_gen = self.sys_slider_anim_gen;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                let keep_going = this
                    .update(cx, |root, cx| {
                        if root.sys_slider_anim_gen != my_gen {
                            return false;
                        }
                        let tv = root.sys_state.volume as f32;
                        let tb = root.sys_state.brightness.unwrap_or(0) as f32;
                        let dv = tv - root.sys_vol_display;
                        let db = tb - root.sys_bright_display;
                        let mut moving = false;
                        if dv.abs() < 0.2 {
                            root.sys_vol_display = tv;
                        } else {
                            root.sys_vol_display += dv * 0.28;
                            moving = true;
                        }
                        if db.abs() < 0.2 {
                            root.sys_bright_display = tb;
                        } else {
                            root.sys_bright_display += db * 0.28;
                            moving = true;
                        }
                        cx.notify();
                        moving
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn run_sys_cmd(&mut self, cmd: glimmer_core::SystemCommand, cx: &mut Context<Self>) {
        // Optimistic immediate UI update so sliders and toggles feel instant.
        let status_msg = match cmd {
            glimmer_core::SystemCommand::SetVolume(v) => {
                self.sys_state.volume = v.min(100);
                self.sys_state.muted = false;
                self.animate_sys_sliders(cx);
                format!("Volume set to {}%", v.min(100))
            }
            glimmer_core::SystemCommand::ToggleMute => {
                self.sys_state.muted = !self.sys_state.muted;
                if self.sys_state.muted {
                    "Audio muted".into()
                } else {
                    "Audio unmuted".into()
                }
            }
            glimmer_core::SystemCommand::SetBrightness(b) => {
                self.sys_state.brightness = Some(b.min(100));
                self.animate_sys_sliders(cx);
                format!("Brightness set to {}%", b.min(100))
            }
            glimmer_core::SystemCommand::SetWifi(on) => {
                self.sys_state.wifi = Some(on);
                if on { "Wi-Fi turned on".into() } else { "Wi-Fi turned off".into() }
            }
            glimmer_core::SystemCommand::ToggleWifi => {
                let on = !self.sys_state.wifi.unwrap_or(false);
                self.sys_state.wifi = Some(on);
                if on { "Wi-Fi turned on".into() } else { "Wi-Fi turned off".into() }
            }
            glimmer_core::SystemCommand::SetBluetooth(on) => {
                self.sys_state.bluetooth = Some(on);
                if on { "Bluetooth turned on".into() } else { "Bluetooth turned off".into() }
            }
            glimmer_core::SystemCommand::ToggleBluetooth => {
                let on = !self.sys_state.bluetooth.unwrap_or(false);
                self.sys_state.bluetooth = Some(on);
                if on { "Bluetooth turned on".into() } else { "Bluetooth turned off".into() }
            }
            glimmer_core::SystemCommand::SetDarkMode(on) => {
                self.sys_state.dark_mode = on;
                self.dark_mode_override = Some(on);
                if on { "Dark mode enabled".into() } else { "Dark mode disabled".into() }
            }
            glimmer_core::SystemCommand::ToggleDarkMode => {
                let on = !self.sys_state.dark_mode;
                self.sys_state.dark_mode = on;
                self.dark_mode_override = Some(on);
                if on { "Dark mode enabled".into() } else { "Dark mode disabled".into() }
            }
        };
        self.status_message = Some(status_msg);
        cx.notify();

        // Execute OS backend asynchronously so the UI thread never stalls.
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { apply_command(cmd) })
                .await;
            if let Err(err) = result {
                let _ = this.update(cx, |root, cx| {
                    warn!("System control failed: {err}");
                    root.status_message = Some(err);
                    root.sys_state = read_system_state();
                    root.animate_sys_sliders(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_system_controls(
        &self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().clone();
        let active_idx = self.sys_index;
        let row_selected_bg = rgba(lerp_rgb_to_rgba(
            palette.bg_row_selected,
            palette.bg_row_selected_blur,
            self.blur_t,
        ));
        let track_bg = rgba(lerp_rgb_to_rgba(
            palette.bg_keycap,
            palette.bg_keycap_blur,
            self.blur_t,
        ));
        let accent = rgb(Theme::ICON_SYS_BG);

        let mut list = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(2.0))
            .px(px(8.0))
            .pb(px(6.0))
            .child(
                div()
                    .absolute()
                    .top(px(self.sys_highlight_y))
                    .left(px(8.0))
                    .right(px(8.0))
                    .h(px(42.0))
                    .rounded(px(8.0))
                    .squircle()
                    .bg(row_selected_bg),
            );

        for (ix, row) in SysRow::ALL.iter().copied().enumerate() {
            let _focused = ix == active_idx;
            let (title, subtitle) = match row {
                SysRow::Volume => (
                    "Volume",
                    if self.sys_state.muted {
                        "Muted · ←/→ Adjust · ↵ Unmute"
                    } else {
                        "←/→ Adjust · ↵ Mute"
                    },
                ),
                SysRow::Brightness => (
                    "Brightness",
                    if self.sys_state.brightness.is_some() {
                        "←/→ Adjust display backlight"
                    } else {
                        "No controllable backlight detected"
                    },
                ),
                SysRow::Wifi => ("Wi-Fi", "Wireless networking · ↵ Toggle"),
                SysRow::Bluetooth => ("Bluetooth", "Bluetooth radio · ↵ Toggle"),
                SysRow::DarkMode => ("Dark Mode", "System appearance · ↵ Toggle"),
                SysRow::Back => ("Back to Launcher", "Or press Esc at any time"),
            };

            let slider_el = |display_val: f32, target_val: u8, muted: bool, is_volume: bool, view_s: gpui::Entity<Self>| {
                let pct = display_val.clamp(0.0, 100.0) / 100.0;
                let track_w = 180.0_f32;
                let fill_w = (track_w * pct).clamp(0.0, track_w);
                let mut bar = div()
                    .relative()
                    .w(px(track_w))
                    .h(px(8.0))
                    .rounded(px(4.0))
                    .bg(track_bg)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(px(fill_w))
                            .rounded(px(4.0))
                            .bg(if muted {
                                rgb(palette.text_muted)
                            } else {
                                accent
                            }),
                    );
                // Clickable 10-step hit segments along the slider bar.
                let mut segments = div().absolute().inset_0().flex();
                for step in 0..=10 {
                    let v = (step * 10) as u8;
                    let vs = view_s.clone();
                    segments = segments.child(
                        div().flex_1().h_full().cursor_pointer().on_mouse_down(
                            gpui::MouseButton::Left,
                            move |_, _, cx| {
                                cx.stop_propagation();
                                vs.update(cx, |this, cx| {
                                    this.sys_index = ix;
                                    this.animate_sys_highlight(cx);
                                    let cmd = if is_volume {
                                        glimmer_core::SystemCommand::SetVolume(v)
                                    } else {
                                        glimmer_core::SystemCommand::SetBrightness(v)
                                    };
                                    this.run_sys_cmd(cmd, cx);
                                });
                            },
                        ),
                    );
                }
                bar = bar.child(segments);

                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(bar)
                    .child(
                        div()
                            .w(px(36.0))
                            .text_size(px(11.5))
                            .text_color(if muted {
                                rgb(palette.text_muted)
                            } else {
                                rgb(palette.text_primary)
                            })
                            .child(format!("{target_val}%")),
                    )
                    .into_any_element()
            };

            let toggle_el = |on: bool, available: bool| {
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(5.0))
                    .squircle()
                    .bg(if on && available { accent } else { track_bg })
                    .text_size(px(10.5))
                    .text_color(if !available {
                        rgb(palette.text_muted)
                    } else if on {
                        rgb(Theme::ICON_TEXT)
                    } else {
                        rgb(palette.text_secondary)
                    })
                    .child(if !available {
                        "N/A"
                    } else if on {
                        "ON"
                    } else {
                        "OFF"
                    })
                    .into_any_element()
            };

            let right_control = match row {
                SysRow::Volume => slider_el(
                    self.sys_vol_display,
                    self.sys_state.volume,
                    self.sys_state.muted,
                    true,
                    view.clone(),
                ),
                SysRow::Brightness => match self.sys_state.brightness {
                    Some(val) => slider_el(self.sys_bright_display, val, false, false, view.clone()),
                    None => div()
                        .text_size(px(11.0))
                        .text_color(rgb(palette.text_muted))
                        .child("Unavailable")
                        .into_any_element(),
                },
                SysRow::Wifi => toggle_el(
                    self.sys_state.wifi.unwrap_or(false),
                    self.sys_state.wifi.is_some(),
                ),
                SysRow::Bluetooth => toggle_el(
                    self.sys_state.bluetooth.unwrap_or(false),
                    self.sys_state.bluetooth.is_some(),
                ),
                SysRow::DarkMode => toggle_el(self.sys_state.dark_mode, true),
                SysRow::Back => div()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .squircle()
                    .bg(track_bg)
                    .text_size(px(10.5))
                    .text_color(rgb(palette.text_secondary))
                    .child("Esc")
                    .into_any_element(),
            };

            let view_row = view.clone();
            list = list.child(
                div()
                    .id(("sys-row", ix))
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .h(px(42.0))
                    .px(px(12.0))
                    .rounded(px(8.0))
                    .squircle()
                    .cursor_pointer()
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        view_row.update(cx, |this, cx| {
                            this.sys_index = ix;
                            this.animate_sys_highlight(cx);
                            match row {
                                SysRow::Volume => {
                                    this.run_sys_cmd(glimmer_core::SystemCommand::ToggleMute, cx);
                                }
                                SysRow::Brightness => {}
                                SysRow::Wifi => {
                                    let next = !this.sys_state.wifi.unwrap_or(false);
                                    this.run_sys_cmd(
                                        glimmer_core::SystemCommand::SetWifi(next),
                                        cx,
                                    );
                                }
                                SysRow::Bluetooth => {
                                    let next = !this.sys_state.bluetooth.unwrap_or(false);
                                    this.run_sys_cmd(
                                        glimmer_core::SystemCommand::SetBluetooth(next),
                                        cx,
                                    );
                                }
                                SysRow::DarkMode => {
                                    let next = !this.sys_state.dark_mode;
                                    this.run_sys_cmd(
                                        glimmer_core::SystemCommand::SetDarkMode(next),
                                        cx,
                                    );
                                }
                                SysRow::Back => {
                                    this.set_pane(ActivePane::Launcher, window, cx);
                                }
                            }
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(rgb(palette.text_primary))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(palette.text_muted))
                                    .child(subtitle),
                            ),
                    )
                    .child(right_control),
            );
        }

        let footer_msg = self
            .status_message
            .clone()
            .unwrap_or_else(|| "↑/↓ Navigate · ←/→ Slide · ↵ Toggle · Esc Back".into());

        div()
            .flex()
            .flex_col()
            .size_full()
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
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(22.0))
                                    .h(px(22.0))
                                    .rounded(px(6.0))
                                    .squircle()
                                    .bg(accent)
                                    .child(
                                        svg()
                                            .path(GlimmerAssets::SLIDERS)
                                            .w(px(14.0))
                                            .h(px(14.0))
                                            .text_color(rgb(Theme::ICON_TEXT)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .text_color(rgb(palette.text_primary))
                                    .child("System Controls"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(18.0))
                    .pb(px(4.0))
                    .text_size(px(11.0))
                    .text_color(rgb(palette.text_secondary))
                    .child("Controls"),
            )
            .child(list)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .pt(px(6.0))
                    .pb(px(10.0))
                    .h(px(52.0))
                    .text_size(px(11.5))
                    .text_color(rgb(palette.text_muted))
                    .child(footer_msg)
                    .child(keycap("Esc", self.blur_t, palette)),
            )
    }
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
        let effective_mode = match (self.config.theme, self.dark_mode_override) {
            (glimmer_core::ThemeMode::System, Some(true)) => glimmer_core::ThemeMode::Dark,
            (glimmer_core::ThemeMode::System, Some(false)) => glimmer_core::ThemeMode::Light,
            (mode, _) => mode,
        };
        let target_is_dark = Theme::resolve(effective_mode, window.appearance()).bg_window
            == Palette::dark().bg_window;
        if self.theme_t.is_none() {
            self.theme_t = Some(if target_is_dark { 1.0 } else { 0.0 });
            self.theme_target_dark = Some(target_is_dark);
        } else if self.theme_target_dark != Some(target_is_dark) {
            self.animate_theme(target_is_dark, cx);
        }
        let palette = Palette::lerp(
            Palette::light(),
            Palette::dark(),
            self.theme_t.unwrap_or(if target_is_dark { 1.0 } else { 0.0 }),
        );
        let card_height = self.window_height.clamp(Theme::SEARCH_BAR_HEIGHT, Theme::WINDOW_HEIGHT);
        #[cfg(not(target_os = "windows"))]
        if self.config.blur {
            // Wait a couple frames so Wayland/Mutter commits the centered full-height
            // initial placement before shrinking the window height to the compact bar.
            if self.blur_frames_rendered < 2 {
                self.blur_frames_rendered += 1;
                cx.notify();
            } else {
                let current_h: f32 = window.viewport_size().height.into();
                if (current_h - card_height).abs() > 0.5 {
                    window.resize(gpui::size(px(Theme::WINDOW_WIDTH), px(card_height)));
                }
            }
        }
        let border_col = lerp_rgba(
            palette.border_blur & 0xffffff00,
            palette.border_blur,
            self.blur_t,
        );
        let blur_t = self.blur_t;
        #[cfg(target_os = "windows")]
        let backdrop_img: Option<Arc<gpui::RenderImage>> =
            if blur_t > 0.001 && let Some(ref b) = self.backdrop {
                let ratio = (card_height / Theme::WINDOW_HEIGHT).clamp(0.0, 1.0);
                let vis_h = ((b.height() as f32 * ratio).round() as usize).clamp(1, b.height());
                if let Some((cached_h, ref img)) = self.backdrop_cache
                    && cached_h == vis_h
                {
                    Some(Arc::clone(img))
                } else {
                    let img = b.slice(ratio);
                    self.backdrop_cache = Some((vis_h, Arc::clone(&img)));
                    Some(img)
                }
            } else {
                None
            };
        #[cfg(not(target_os = "windows"))]
        let backdrop_img: Option<Arc<gpui::RenderImage>> = None;
        let has_backdrop = backdrop_img.is_some();
        let card_bg = rgba(lerp_rgb_to_rgba(
            palette.bg_window,
            palette.bg_window_blur,
            blur_t,
        ));
        let card = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .h(px(card_height))
            .when(!has_backdrop, |this| this.bg(card_bg))
            .border_1()
            .border_color(rgba(border_col))
            .rounded(px(16.0))
            .squircle()
            .overflow_hidden()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .when_some(backdrop_img, |this, backdrop| {
                this.child(
                    img(backdrop)
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(px(card_height))
                        .rounded(px(16.0))
                        .squircle()
                        .object_fit(gpui::ObjectFit::Fill)
                        .opacity(blur_t),
                )
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .size_full()
                    .rounded(px(16.0))
                    .squircle()
                    .overflow_hidden()
                    .when(has_backdrop, |this| this.bg(card_bg))
                    .child(match self.pane {
                        ActivePane::Launcher => self.render_launcher(palette, cx).into_any_element(),
                        ActivePane::Settings => self.render_settings(palette, cx).into_any_element(),
                        ActivePane::SystemControls => {
                            self.render_system_controls(palette, cx).into_any_element()
                        }
                    }),
            )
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
