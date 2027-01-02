use anyhow::Result;
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

/// Embedded Solar bold-duotone SVG icons used for files, commands, and app fallbacks.
pub struct GlimmerAssets;

impl GlimmerAssets {
    pub const APP: &'static str = "icons/app.svg";
    pub const FOLDER: &'static str = "icons/folder.svg";
    pub const FILE: &'static str = "icons/file.svg";
    pub const FILE_TEXT: &'static str = "icons/file-text.svg";
    pub const SETTINGS: &'static str = "icons/settings.svg";
    pub const REFRESH: &'static str = "icons/refresh.svg";
    pub const QUIT: &'static str = "icons/quit.svg";
    pub const CALCULATOR: &'static str = "icons/calculator.svg";
    pub const SLIDERS: &'static str = "icons/sliders.svg";

    const ALL: &'static [(&'static str, &'static [u8])] = &[
        (Self::APP, include_bytes!("../assets/icons/app.svg")),
        (Self::FOLDER, include_bytes!("../assets/icons/folder.svg")),
        (Self::FILE, include_bytes!("../assets/icons/file.svg")),
        (
            Self::FILE_TEXT,
            include_bytes!("../assets/icons/file-text.svg"),
        ),
        (
            Self::SETTINGS,
            include_bytes!("../assets/icons/settings.svg"),
        ),
        (Self::REFRESH, include_bytes!("../assets/icons/refresh.svg")),
        (Self::QUIT, include_bytes!("../assets/icons/quit.svg")),
        (
            Self::CALCULATOR,
            include_bytes!("../assets/icons/calculator.svg"),
        ),
        (
            Self::SLIDERS,
            include_bytes!("../assets/icons/sliders.svg"),
        ),
    ];
}

impl AssetSource for GlimmerAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::ALL
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Self::ALL
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}
