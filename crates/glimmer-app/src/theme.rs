use glimmer_core::ThemeMode;
use gpui::WindowAppearance;

/// Active surface/typography palette resolved for the current Light or Dark theme.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_window: u32,
    pub bg_window_blur: u32,
    pub bg_row_selected: u32,
    pub bg_row_selected_blur: u32,
    pub bg_footer_pill: u32,
    pub bg_footer_pill_blur: u32,
    pub bg_keycap: u32,
    pub bg_keycap_blur: u32,

    pub border_keycap: u32,
    pub border_keycap_blur: u32,
    pub border_blur: u32,

    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
}

impl Palette {
    /// Raycast-inspired dark neutral palette.
    pub const fn dark() -> Self {
        Self {
            bg_window: 0x1a1a1c,
            bg_window_blur: 0x1a1a1cb8,
            bg_row_selected: 0x2e2e32,
            bg_row_selected_blur: 0xffffff18,
            bg_footer_pill: 0x222225,
            bg_footer_pill_blur: 0xffffff12,
            bg_keycap: 0x2c2c30,
            bg_keycap_blur: 0xffffff18,
            border_keycap: 0x3a3a40,
            border_keycap_blur: 0xffffff22,
            border_blur: 0xffffff1f,
            text_primary: 0xf0f0f2,
            text_secondary: 0x8e8e93,
            text_muted: 0x636369,
        }
    }

    /// Clean Raycast-inspired light neutral palette.
    pub const fn light() -> Self {
        Self {
            bg_window: 0xf5f5f7,
            bg_window_blur: 0xf5f5f7c4,
            bg_row_selected: 0xe5e5ea,
            bg_row_selected_blur: 0x00000010,
            bg_footer_pill: 0xebebef,
            bg_footer_pill_blur: 0x0000000d,
            bg_keycap: 0xe2e2e7,
            bg_keycap_blur: 0x00000010,
            border_keycap: 0xd1d1d6,
            border_keycap_blur: 0x00000018,
            border_blur: 0x0000001a,
            text_primary: 0x1c1c1e,
            text_secondary: 0x636366,
            text_muted: 0x8e8e93,
        }
    }
}

pub struct Theme;

impl Theme {
    // Icon glyphs inside colored accent tiles stay bright in both themes.
    pub const ICON_TEXT: u32 = 0xf0f0f2;

    // Small Raycast-style icon tile accents
    pub const ICON_CMD_BG: u32 = 0x4b7bf5;
    pub const ICON_SETTINGS_BG: u32 = 0x7c5ce6;
    pub const ICON_QUIT_BG: u32 = 0xd9534f;
    pub const ICON_DIR_BG: u32 = 0x3f8f8b;
    pub const ICON_FILE_BG: u32 = 0x3a3a40;
    pub const ICON_APP_BG: u32 = 0xe07a3d;

    pub const WINDOW_WIDTH: f32 = 660.0;
    pub const WINDOW_HEIGHT: f32 = 420.0;
    pub const SEARCH_BAR_HEIGHT: f32 = 52.0;

    pub fn resolve(mode: ThemeMode, system_appearance: WindowAppearance) -> Palette {
        match mode {
            ThemeMode::Light => Palette::light(),
            ThemeMode::Dark => Palette::dark(),
            ThemeMode::System => match system_appearance {
                WindowAppearance::Light | WindowAppearance::VibrantLight => Palette::light(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Palette::dark(),
            },
        }
    }
}
