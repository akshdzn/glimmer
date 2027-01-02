use glimmer_core::ThemeMode;
use gpui::WindowAppearance;

/// Active surface/typography palette resolved for the current Light or Dark theme.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_window: u32,
    pub bg_window_blur: u32,
    pub bg_row_selected: u32,
    pub bg_row_selected_blur: u32,
    pub bg_keycap: u32,
    pub bg_keycap_blur: u32,

    pub border_keycap: u32,
    pub border_keycap_blur: u32,
    pub border_blur: u32,

    pub glass_pill_bg_top: u32,
    pub glass_pill_bg_bottom: u32,
    pub glass_pill_bg_top_blur: u32,
    pub glass_pill_bg_bottom_blur: u32,
    pub glass_pill_rim_a: u32,
    pub glass_pill_rim_a_blur: u32,
    pub glass_pill_rim_b: u32,
    pub glass_pill_rim_b_blur: u32,
    pub glass_pill_shadow: u32,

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
            bg_keycap: 0x2c2c30,
            bg_keycap_blur: 0xffffff18,
            border_keycap: 0x3a3a40,
            border_keycap_blur: 0xffffff22,
            border_blur: 0xffffff1f,
            glass_pill_bg_top: 0x222225ff,
            glass_pill_bg_bottom: 0x2a2a2eff,
            glass_pill_bg_top_blur: 0xffffff00,
            glass_pill_bg_bottom_blur: 0xffffff14,
            glass_pill_rim_a: 0xffffff17,
            glass_pill_rim_a_blur: 0xffffff45,
            glass_pill_rim_b: 0xffffff1f,
            glass_pill_rim_b_blur: 0xffffff56,
            glass_pill_shadow: 0x00000040,
            text_primary: 0xf0f0f2,
            text_secondary: 0xb8b8bf,
            text_muted: 0x9c9ca6,
        }
    }

    /// Clean Raycast-inspired light neutral palette.
    pub const fn light() -> Self {
        Self {
            bg_window: 0xf5f5f7,
            bg_window_blur: 0xf5f5f7c4,
            bg_row_selected: 0xe5e5ea,
            bg_row_selected_blur: 0x00000010,
            bg_keycap: 0xe2e2e7,
            bg_keycap_blur: 0x00000010,
            border_keycap: 0xd1d1d6,
            border_keycap_blur: 0x00000018,
            border_blur: 0x0000001a,
            glass_pill_bg_top: 0xf4f4f7ff,
            glass_pill_bg_bottom: 0xe6e6ebff,
            glass_pill_bg_top_blur: 0xffffff1a,
            glass_pill_bg_bottom_blur: 0xffffff4d,
            glass_pill_rim_a: 0x00000011,
            glass_pill_rim_a_blur: 0x00000014,
            glass_pill_rim_b: 0xffffff80,
            glass_pill_rim_b_blur: 0xffffff66,
            glass_pill_shadow: 0x00000022,
            text_primary: 0x1c1c1e,
            text_secondary: 0x48484d,
            text_muted: 0x636369,
        }
    }
    /// Smoothly interpolate every color between `from` and `to` by `t` in `[0.0, 1.0]`.
    pub fn lerp(from: Self, to: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.001 {
            return from;
        }
        if t >= 0.999 {
            return to;
        }
        Self {
            bg_window: lerp_rgb(from.bg_window, to.bg_window, t),
            bg_window_blur: lerp_rgba(from.bg_window_blur, to.bg_window_blur, t),
            bg_row_selected: lerp_rgb(from.bg_row_selected, to.bg_row_selected, t),
            bg_row_selected_blur: lerp_rgba(from.bg_row_selected_blur, to.bg_row_selected_blur, t),
            bg_keycap: lerp_rgb(from.bg_keycap, to.bg_keycap, t),
            bg_keycap_blur: lerp_rgba(from.bg_keycap_blur, to.bg_keycap_blur, t),
            border_keycap: lerp_rgb(from.border_keycap, to.border_keycap, t),
            border_keycap_blur: lerp_rgba(from.border_keycap_blur, to.border_keycap_blur, t),
            border_blur: lerp_rgba(from.border_blur, to.border_blur, t),
            glass_pill_bg_top: lerp_rgba(from.glass_pill_bg_top, to.glass_pill_bg_top, t),
            glass_pill_bg_bottom: lerp_rgba(from.glass_pill_bg_bottom, to.glass_pill_bg_bottom, t),
            glass_pill_bg_top_blur: lerp_rgba(
                from.glass_pill_bg_top_blur,
                to.glass_pill_bg_top_blur,
                t,
            ),
            glass_pill_bg_bottom_blur: lerp_rgba(
                from.glass_pill_bg_bottom_blur,
                to.glass_pill_bg_bottom_blur,
                t,
            ),
            glass_pill_rim_a: lerp_rgba(from.glass_pill_rim_a, to.glass_pill_rim_a, t),
            glass_pill_rim_a_blur: lerp_rgba(
                from.glass_pill_rim_a_blur,
                to.glass_pill_rim_a_blur,
                t,
            ),
            glass_pill_rim_b: lerp_rgba(from.glass_pill_rim_b, to.glass_pill_rim_b, t),
            glass_pill_rim_b_blur: lerp_rgba(
                from.glass_pill_rim_b_blur,
                to.glass_pill_rim_b_blur,
                t,
            ),
            glass_pill_shadow: lerp_rgba(from.glass_pill_shadow, to.glass_pill_shadow, t),
            text_primary: lerp_rgb(from.text_primary, to.text_primary, t),
            text_secondary: lerp_rgb(from.text_secondary, to.text_secondary, t),
            text_muted: lerp_rgb(from.text_muted, to.text_muted, t),
        }
    }
}

/// Linearly interpolate two `0xRRGGBB` colors by `t` in `[0.0, 1.0]`.
pub fn lerp_rgb(from: u32, to: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let ch = |shift: u32| -> u32 {
        let a = ((from >> shift) & 0xff) as f32;
        let b = ((to >> shift) & 0xff) as f32;
        (a * inv + b * t).round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Linearly interpolate two `0xRRGGBBAA` colors by `t` in `[0.0, 1.0]`.
pub fn lerp_rgba(from: u32, to: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let ch = |shift: u32| -> u32 {
        let a = ((from >> shift) & 0xff) as f32;
        let b = ((to >> shift) & 0xff) as f32;
        (a * inv + b * t).round().clamp(0.0, 255.0) as u32
    };
    (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Linearly interpolate an opaque `0xRRGGBB` color to a `0xRRGGBBAA` color by `t` in `[0.0, 1.0]`.
#[inline]
pub fn lerp_rgb_to_rgba(from_rgb: u32, to_rgba: u32, t: f32) -> u32 {
    lerp_rgba((from_rgb << 8) | 0xff, to_rgba, t)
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
    pub const ICON_CALC_BG: u32 = 0x2e9e6b;
    pub const ICON_SYS_BG: u32 = 0x2f80ed;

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
