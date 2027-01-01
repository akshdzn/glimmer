use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Platform-agnostic key codes supported by Glimmer's hotkey model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HotkeyCode {
    Space,
    Return,
    Escape,
    Tab,
    Backspace,
    A, B, C, D, E, F, G, H, I, J, K, L, M,
    N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    #[serde(rename = "0")]
    Key0,
    #[serde(rename = "1")]
    Key1,
    #[serde(rename = "2")]
    Key2,
    #[serde(rename = "3")]
    Key3,
    #[serde(rename = "4")]
    Key4,
    #[serde(rename = "5")]
    Key5,
    #[serde(rename = "6")]
    Key6,
    #[serde(rename = "7")]
    Key7,
    #[serde(rename = "8")]
    Key8,
    #[serde(rename = "9")]
    Key9,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    Slash,
    Comma,
    Period,
    Semicolon,
}

impl HotkeyCode {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Space => "Space",
            Self::Return => "Enter",
            Self::Escape => "Esc",
            Self::Tab => "Tab",
            Self::Backspace => "Backspace",
            Self::A => "A", Self::B => "B", Self::C => "C", Self::D => "D",
            Self::E => "E", Self::F => "F", Self::G => "G", Self::H => "H",
            Self::I => "I", Self::J => "J", Self::K => "K", Self::L => "L",
            Self::M => "M", Self::N => "N", Self::O => "O", Self::P => "P",
            Self::Q => "Q", Self::R => "R", Self::S => "S", Self::T => "T",
            Self::U => "U", Self::V => "V", Self::W => "W", Self::X => "X",
            Self::Y => "Y", Self::Z => "Z",
            Self::Key0 => "0", Self::Key1 => "1", Self::Key2 => "2", Self::Key3 => "3",
            Self::Key4 => "4", Self::Key5 => "5", Self::Key6 => "6", Self::Key7 => "7",
            Self::Key8 => "8", Self::Key9 => "9",
            Self::F1 => "F1", Self::F2 => "F2", Self::F3 => "F3", Self::F4 => "F4",
            Self::F5 => "F5", Self::F6 => "F6", Self::F7 => "F7", Self::F8 => "F8",
            Self::F9 => "F9", Self::F10 => "F10", Self::F11 => "F11", Self::F12 => "F12",
            Self::Slash => "/",
            Self::Comma => ",",
            Self::Period => ".",
            Self::Semicolon => ";",
        }
    }

    pub fn xdg_name(self) -> &'static str {
        match self {
            Self::Space => "space",
            Self::Return => "Return",
            Self::Escape => "Escape",
            Self::Tab => "Tab",
            Self::Backspace => "BackSpace",
            Self::A => "a", Self::B => "b", Self::C => "c", Self::D => "d",
            Self::E => "e", Self::F => "f", Self::G => "g", Self::H => "h",
            Self::I => "i", Self::J => "j", Self::K => "k", Self::L => "l",
            Self::M => "m", Self::N => "n", Self::O => "o", Self::P => "p",
            Self::Q => "q", Self::R => "r", Self::S => "s", Self::T => "t",
            Self::U => "u", Self::V => "v", Self::W => "w", Self::X => "x",
            Self::Y => "y", Self::Z => "z",
            Self::Key0 => "0", Self::Key1 => "1", Self::Key2 => "2", Self::Key3 => "3",
            Self::Key4 => "4", Self::Key5 => "5", Self::Key6 => "6", Self::Key7 => "7",
            Self::Key8 => "8", Self::Key9 => "9",
            Self::F1 => "F1", Self::F2 => "F2", Self::F3 => "F3", Self::F4 => "F4",
            Self::F5 => "F5", Self::F6 => "F6", Self::F7 => "F7", Self::F8 => "F8",
            Self::F9 => "F9", Self::F10 => "F10", Self::F11 => "F11", Self::F12 => "F12",
            Self::Slash => "slash",
            Self::Comma => "comma",
            Self::Period => "period",
            Self::Semicolon => "semicolon",
        }
    }

    pub fn parse(token: &str) -> Result<Self> {
        let lower = token.trim().to_ascii_lowercase();
        let code = match lower.as_str() {
            "space" => Self::Space,
            "return" | "enter" => Self::Return,
            "escape" | "esc" => Self::Escape,
            "tab" => Self::Tab,
            "backspace" => Self::Backspace,
            "a" => Self::A, "b" => Self::B, "c" => Self::C, "d" => Self::D,
            "e" => Self::E, "f" => Self::F, "g" => Self::G, "h" => Self::H,
            "i" => Self::I, "j" => Self::J, "k" => Self::K, "l" => Self::L,
            "m" => Self::M, "n" => Self::N, "o" => Self::O, "p" => Self::P,
            "q" => Self::Q, "r" => Self::R, "s" => Self::S, "t" => Self::T,
            "u" => Self::U, "v" => Self::V, "w" => Self::W, "x" => Self::X,
            "y" => Self::Y, "z" => Self::Z,
            "0" => Self::Key0, "1" => Self::Key1, "2" => Self::Key2, "3" => Self::Key3,
            "4" => Self::Key4, "5" => Self::Key5, "6" => Self::Key6, "7" => Self::Key7,
            "8" => Self::Key8, "9" => Self::Key9,
            "f1" => Self::F1, "f2" => Self::F2, "f3" => Self::F3, "f4" => Self::F4,
            "f5" => Self::F5, "f6" => Self::F6, "f7" => Self::F7, "f8" => Self::F8,
            "f9" => Self::F9, "f10" => Self::F10, "f11" => Self::F11, "f12" => Self::F12,
            "/" | "slash" => Self::Slash,
            "," | "comma" => Self::Comma,
            "." | "period" => Self::Period,
            ";" | "semicolon" => Self::Semicolon,
            _ => bail!("Unknown key token: '{token}'"),
        };
        Ok(code)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    pub key: HotkeyCode,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self::super_shift_space()
    }
}

impl Hotkey {
    /// Default launch hotkey: Super+Shift+Space.
    pub fn super_shift_space() -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: true,
            meta: true,
            key: HotkeyCode::Space,
        }
    }

    /// Returns true if at least one modifier key is held.
    pub fn has_modifier(&self) -> bool {
        self.ctrl || self.alt || self.shift || self.meta
    }

    /// Human-readable display label for the UI (e.g. "Super + Shift + Space").
    pub fn display(&self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.meta {
            parts.push("Super");
        }
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(self.key.display_name());
        parts.join(" + ")
    }

    /// XDG GlobalShortcuts portal trigger format (e.g. "LOGO+SHIFT+space").
    pub fn to_xdg_trigger(&self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.meta {
            parts.push("LOGO");
        }
        if self.ctrl {
            parts.push("CTRL");
        }
        if self.alt {
            parts.push("ALT");
        }
        if self.shift {
            parts.push("SHIFT");
        }
        parts.push(self.key.xdg_name());
        parts.join("+")
    }

    /// Parse a hotkey string like "Super+Shift+Space" or "LOGO+SHIFT+space".
    pub fn parse(input: &str) -> Result<Self> {
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut meta = false;
        let mut key: Option<HotkeyCode> = None;

        for raw_part in input.split('+') {
            let part = raw_part.trim();
            if part.is_empty() {
                continue;
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" | "option" => alt = true,
                "shift" => shift = true,
                "super" | "meta" | "logo" | "cmd" | "command" | "win" => meta = true,
                _ => {
                    if key.is_some() {
                        bail!("Multiple non-modifier keys in hotkey: '{input}'");
                    }
                    key = Some(HotkeyCode::parse(part)?);
                }
            }
        }

        let key = key.ok_or_else(|| anyhow!("Hotkey must contain a non-modifier key: '{input}'"))?;
        Ok(Self {
            ctrl,
            alt,
            shift,
            meta,
            key,
        })
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkey_is_super_shift_space() {
        let hk = Hotkey::default();
        assert!(hk.meta && hk.shift && !hk.ctrl && !hk.alt);
        assert_eq!(hk.key, HotkeyCode::Space);
        assert_eq!(hk.display(), "Super + Shift + Space");
        assert_eq!(hk.to_xdg_trigger(), "LOGO+SHIFT+space");
    }

    #[test]
    fn roundtrip_parse() {
        let hk = Hotkey::parse("Ctrl + Alt + K").unwrap();
        assert_eq!(hk.to_xdg_trigger(), "CTRL+ALT+k");
        assert_eq!(Hotkey::parse(&hk.to_xdg_trigger()).unwrap(), hk);
    }

    #[test]
    fn rejects_modifier_only() {
        assert!(Hotkey::parse("Super+Shift").is_err());
        assert!(Hotkey::parse("").is_err());
    }
}
