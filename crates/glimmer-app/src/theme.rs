/// Opaque dark neutral palette modeled directly after Raycast (no backdrop blur).
pub struct Theme;

impl Theme {
    // Surfaces
    pub const BG_WINDOW: u32 = 0x1a1a1c;
    pub const BG_WINDOW_BLUR: u32 = 0x1a1a1cb8;
    pub const BG_ROW_SELECTED: u32 = 0x2e2e32;
    pub const BG_ROW_SELECTED_BLUR: u32 = 0xffffff18;
    pub const BG_FOOTER_PILL: u32 = 0x222225;
    pub const BG_FOOTER_PILL_BLUR: u32 = 0xffffff12;
    pub const BG_KEYCAP: u32 = 0x2c2c30;
    pub const BG_KEYCAP_BLUR: u32 = 0xffffff18;

    // Hairline strictly for tiny keycaps / floating footer pill
    pub const BORDER_KEYCAP: u32 = 0x3a3a40;
    pub const BORDER_KEYCAP_BLUR: u32 = 0xffffff22;
    pub const BORDER_BLUR: u32 = 0xffffff1f;

    // Typography
    pub const TEXT_PRIMARY: u32 = 0xf0f0f2;
    pub const TEXT_SECONDARY: u32 = 0x8e8e93;
    pub const TEXT_MUTED: u32 = 0x636369;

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
}
