/// Centralized dark neutral theme tokens inspired by Raycast.
pub struct Theme;

impl Theme {
    pub const BG_WINDOW: u32 = 0x161618;
    pub const BG_SURFACE: u32 = 0x1e1e22;
    pub const BG_ROW_SELECTED: u32 = 0x2c2c34;
    pub const BG_ROW_HOVER: u32 = 0x24242a;
    pub const BG_BADGE: u32 = 0x2e2e38;
    pub const BG_KEYCAP: u32 = 0x2a2a32;

    pub const BORDER_SUBTLE: u32 = 0x2e2e35;
    pub const BORDER_FOCUS: u32 = 0x7c8cff;

    pub const TEXT_PRIMARY: u32 = 0xf2f2f5;
    pub const TEXT_SECONDARY: u32 = 0xa0a0ad;
    pub const TEXT_MUTED: u32 = 0x6f6f7d;
    pub const TEXT_ACCENT: u32 = 0x9aa6ff;
    pub const TEXT_DANGER: u32 = 0xff7b7b;
    pub const TEXT_WARNING: u32 = 0xf5c06b;

    pub const WINDOW_WIDTH: f32 = 680.0;
    pub const WINDOW_HEIGHT: f32 = 460.0;
}
