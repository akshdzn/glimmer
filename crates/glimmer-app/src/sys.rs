use glimmer_core::{Action, ItemIcon, Query, SearchItem, SearchProvider, SystemCommand};
use std::process::Command;

/// Snapshot of current system control states rendered on the System Controls page.
#[derive(Debug, Clone, Default)]
pub struct SystemState {
    pub volume: u8,
    pub muted: bool,
    pub brightness: Option<u8>,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub dark_mode: bool,
}

/// Search provider for natural-language system control commands and the `sys` page.
#[derive(Default)]
pub struct SystemControlProvider;

impl SystemControlProvider {
    pub fn new() -> Self {
        Self
    }
}

impl SearchProvider for SystemControlProvider {
    fn id(&self) -> &'static str {
        "sys"
    }

    fn search(&self, query: &Query) -> Vec<SearchItem> {
        let raw = query.trimmed();
        if raw.is_empty() {
            return Vec::new();
        }
        let lower = raw.to_lowercase();

        // Direct match for opening the System Controls page.
        if matches!(lower.as_str(), "sys" | "system" | "system controls" | "controls") {
            return vec![SearchItem {
                id: "sys:open".into(),
                provider_id: "sys",
                title: "System Controls".into(),
                subtitle: "Adjust volume, brightness, Wi-Fi, Bluetooth, and dark mode".into(),
                score: 2400,
                match_indices: Vec::new(),
                icon: ItemIcon::Command("cmd:sys"),
                actions: vec![Action::OpenSystemControls],
            }];
        }

        // Prefix match for "sys" / "system"
        let mut items = Vec::new();
        if "system controls".starts_with(&lower) && lower.len() >= 2 {
            items.push(SearchItem {
                id: "sys:open".into(),
                provider_id: "sys",
                title: "System Controls".into(),
                subtitle: "Adjust volume, brightness, Wi-Fi, Bluetooth, and dark mode".into(),
                score: 1700,
                match_indices: (0..lower.len() as u32).collect(),
                icon: ItemIcon::Command("cmd:sys"),
                actions: vec![Action::OpenSystemControls],
            });
        }

        // Strip an optional leading "sys " prefix so both "set vol 20" and "sys set vol 20" work.
        let cmd_text = lower
            .strip_prefix("sys ")
            .or_else(|| lower.strip_prefix("system "))
            .unwrap_or(&lower)
            .trim();

        if let Some((cmd, title, subtitle)) = parse_system_command(cmd_text) {
            items.push(SearchItem {
                id: format!("sys:cmd:{cmd_text}"),
                provider_id: "sys",
                title,
                subtitle,
                score: 2450,
                match_indices: Vec::new(),
                icon: ItemIcon::Command("cmd:sys"),
                actions: vec![Action::SystemControl(cmd)],
            });
        }

        items
    }
}

/// Parse natural-language system commands into a structured `SystemCommand`.
pub fn parse_system_command(input: &str) -> Option<(SystemCommand, String, String)> {
    let normalized = input
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        return None;
    }

    // Mute / unmute
    if matches!(normalized.as_str(), "mute" | "unmute" | "toggle mute") {
        return Some((
            SystemCommand::ToggleMute,
            "Toggle Mute".into(),
            "Mute or unmute system audio".into(),
        ));
    }

    // Check explicit numeric level commands:
    // "set volume to 20", "set vol 20", "volume 20%", "bright 80", etc.
    let stripped = normalized
        .strip_prefix("set ")
        .unwrap_or(&normalized);

    for (aliases, is_volume) in [
        (&["volume", "vol", "sound"][..], true),
        (&["brightness", "bright", "screen"][..], false),
    ] {
        for alias in aliases {
            if let Some(rest) = stripped.strip_prefix(alias) {
                let rest = rest.trim();
                let rest = rest
                    .strip_prefix("to ")
                    .or_else(|| rest.strip_prefix("= "))
                    .unwrap_or(rest)
                    .trim();
                let num_str = rest.strip_suffix('%').unwrap_or(rest).trim();
                if let Ok(val) = num_str.parse::<u16>() {
                    let clamped = val.min(100) as u8;
                    return if is_volume {
                        Some((
                            SystemCommand::SetVolume(clamped),
                            format!("Set Volume to {clamped}%"),
                            "System audio output level".into(),
                        ))
                    } else {
                        Some((
                            SystemCommand::SetBrightness(clamped),
                            format!("Set Brightness to {clamped}%"),
                            "Display backlight level".into(),
                        ))
                    };
                }
            }
        }
    }

    // Light mode alias
    if matches!(normalized.as_str(), "light mode" | "turn on light mode" | "enable light mode") {
        return Some((
            SystemCommand::SetDarkMode(false),
            "Turn Off Dark Mode".into(),
            "Switch system appearance to Light".into(),
        ));
    }

    // Determine desired toggle action: Some(true), Some(false), or None (toggle)
    let (action, target) = if let Some(t) = normalized
        .strip_prefix("turn off ")
        .or_else(|| normalized.strip_prefix("disable "))
        .or_else(|| normalized.strip_prefix("switch off "))
    {
        (Some(false), t.trim())
    } else if let Some(t) = normalized
        .strip_prefix("turn on ")
        .or_else(|| normalized.strip_prefix("enable "))
        .or_else(|| normalized.strip_prefix("switch on "))
    {
        (Some(true), t.trim())
    } else if let Some(t) = normalized.strip_prefix("toggle ") {
        (None, t.trim())
    } else if let Some(t) = normalized.strip_suffix(" off") {
        (Some(false), t.trim())
    } else if let Some(t) = normalized.strip_suffix(" on") {
        (Some(true), t.trim())
    } else {
        (None, normalized.as_str())
    };

    match target {
        "wifi" | "wi-fi" | "wireless" => Some(match action {
            Some(true) => (
                SystemCommand::SetWifi(true),
                "Turn On Wi-Fi".into(),
                "Enable wireless networking".into(),
            ),
            Some(false) => (
                SystemCommand::SetWifi(false),
                "Turn Off Wi-Fi".into(),
                "Disable wireless networking".into(),
            ),
            None => (
                SystemCommand::ToggleWifi,
                "Toggle Wi-Fi".into(),
                "Turn wireless networking on or off".into(),
            ),
        }),
        "bluetooth" | "bt" => Some(match action {
            Some(true) => (
                SystemCommand::SetBluetooth(true),
                "Turn On Bluetooth".into(),
                "Enable Bluetooth radio".into(),
            ),
            Some(false) => (
                SystemCommand::SetBluetooth(false),
                "Turn Off Bluetooth".into(),
                "Disable Bluetooth radio".into(),
            ),
            None => (
                SystemCommand::ToggleBluetooth,
                "Toggle Bluetooth".into(),
                "Turn Bluetooth radio on or off".into(),
            ),
        }),
        "dark mode" | "dark" | "dark theme" => Some(match action {
            Some(true) => (
                SystemCommand::SetDarkMode(true),
                "Turn On Dark Mode".into(),
                "Switch system appearance to Dark".into(),
            ),
            Some(false) => (
                SystemCommand::SetDarkMode(false),
                "Turn Off Dark Mode".into(),
                "Switch system appearance to Light".into(),
            ),
            None => (
                SystemCommand::ToggleDarkMode,
                "Toggle Dark Mode".into(),
                "Switch between Light and Dark appearance".into(),
            ),
        }),
        _ => None,
    }
}

pub fn read_system_state() -> SystemState {
    let (volume, muted) = read_volume();
    SystemState {
        volume,
        muted,
        brightness: read_brightness(),
        wifi: read_wifi(),
        bluetooth: read_bluetooth(),
        dark_mode: read_dark_mode(),
    }
}

pub fn apply_command(cmd: SystemCommand) -> Result<String, String> {
    match cmd {
        SystemCommand::SetVolume(v) => {
            let v = v.min(100);
            set_volume(v)?;
            Ok(format!("Volume set to {v}%"))
        }
        SystemCommand::ToggleMute => {
            toggle_mute()?;
            Ok("Toggled audio mute".into())
        }
        SystemCommand::SetBrightness(b) => {
            let b = b.min(100);
            set_brightness(b)?;
            Ok(format!("Brightness set to {b}%"))
        }
        SystemCommand::SetWifi(on) => {
            set_wifi(on)?;
            Ok(if on {
                "Wi-Fi turned on".into()
            } else {
                "Wi-Fi turned off".into()
            })
        }
        SystemCommand::ToggleWifi => {
            let next = !read_wifi().unwrap_or(false);
            set_wifi(next)?;
            Ok(if next {
                "Wi-Fi turned on".into()
            } else {
                "Wi-Fi turned off".into()
            })
        }
        SystemCommand::SetBluetooth(on) => {
            set_bluetooth(on)?;
            Ok(if on {
                "Bluetooth turned on".into()
            } else {
                "Bluetooth turned off".into()
            })
        }
        SystemCommand::ToggleBluetooth => {
            let next = !read_bluetooth().unwrap_or(false);
            set_bluetooth(next)?;
            Ok(if next {
                "Bluetooth turned on".into()
            } else {
                "Bluetooth turned off".into()
            })
        }
        SystemCommand::SetDarkMode(on) => {
            set_dark_mode(on)?;
            Ok(if on {
                "Dark mode enabled".into()
            } else {
                "Dark mode disabled".into()
            })
        }
        SystemCommand::ToggleDarkMode => {
            let next = !read_dark_mode();
            set_dark_mode(next)?;
            Ok(if next {
                "Dark mode enabled".into()
            } else {
                "Dark mode disabled".into()
            })
        }
    }
}

fn run_output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn run_ok(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

#[cfg(target_os = "linux")]
fn read_volume() -> (u8, bool) {
    if let Some(out) = run_output("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        let muted = out.contains("MUTED");
        let vol = out
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<f32>().ok())
            .map(|v| (v * 100.0).round().clamp(0.0, 100.0) as u8)
            .unwrap_or(50);
        return (vol, muted);
    }
    if let Some(out) = run_output("pactl", &["get-sink-volume", "@DEFAULT_SINK@"]) {
        let vol = out
            .split('%')
            .next()
            .and_then(|s| s.split_whitespace().last())
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(50)
            .min(100);
        let muted = run_output("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])
            .is_some_and(|s| s.contains("yes"));
        return (vol, muted);
    }
    (50, false)
}

#[cfg(target_os = "linux")]
fn set_volume(vol: u8) -> Result<(), String> {
    let wp = format!("{:.2}", vol as f32 / 100.0);
    if run_ok("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &wp]) {
        return Ok(());
    }
    let pct = format!("{vol}%");
    if run_ok("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pct]) {
        return Ok(());
    }
    if run_ok("amixer", &["sset", "Master", &pct]) {
        return Ok(());
    }
    Err("No volume backend available (wpctl/pactl/amixer)".into())
}

#[cfg(target_os = "linux")]
fn toggle_mute() -> Result<(), String> {
    if run_ok("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]) {
        return Ok(());
    }
    if run_ok("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]) {
        return Ok(());
    }
    if run_ok("amixer", &["sset", "Master", "toggle"]) {
        return Ok(());
    }
    Err("No volume backend available".into())
}

#[cfg(target_os = "linux")]
fn read_brightness() -> Option<u8> {
    // 1. brightnessctl -m
    if let Some(out) = run_output("brightnessctl", &["-m"]) {
        if let Some(pct) = out.split(',').nth(3) {
            if let Ok(v) = pct.trim_end_matches('%').parse::<u8>() {
                return Some(v.min(100));
            }
        }
    }
    // 2. Direct sysfs backlight
    if let Ok(entries) = std::fs::read_dir("/sys/class/backlight") {
        for entry in entries.flatten() {
            let dir = entry.path();
            let cur = std::fs::read_to_string(dir.join("brightness"))
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok());
            let max = std::fs::read_to_string(dir.join("max_brightness"))
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok());
            if let (Some(c), Some(m)) = (cur, max)
                && m > 0.0
            {
                return Some(((c / m) * 100.0).round().clamp(0.0, 100.0) as u8);
            }
        }
    }
    // 3. GNOME SettingsDaemon D-Bus
    if let Some(out) = run_output(
        "busctl",
        &[
            "--user",
            "get-property",
            "org.gnome.SettingsDaemon.Power",
            "/org/gnome/SettingsDaemon/Power",
            "org.gnome.SettingsDaemon.Power.Screen",
            "Brightness",
        ],
    ) {
        if let Some(val) = out.split_whitespace().last().and_then(|s| s.parse::<i32>().ok()) {
            if (0..=100).contains(&val) {
                return Some(val as u8);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn set_brightness(val: u8) -> Result<(), String> {
    let pct = format!("{val}%");
    if run_ok("brightnessctl", &["set", &pct]) {
        return Ok(());
    }
    // Universal systemd-logind API (works without root or brightnessctl).
    if let Ok(entries) = std::fs::read_dir("/sys/class/backlight") {
        let mut applied = false;
        for entry in entries.flatten() {
            let dev_name = entry.file_name().to_string_lossy().into_owned();
            let max = std::fs::read_to_string(entry.path().join("max_brightness"))
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok());
            if let Some(m) = max
                && m > 0.0
            {
                let raw = ((val as f32 / 100.0) * m).round().clamp(0.0, m) as u32;
                let raw_str = raw.to_string();
                if run_ok(
                    "busctl",
                    &[
                        "--system",
                        "call",
                        "org.freedesktop.login1",
                        "/org/freedesktop/login1/session/auto",
                        "org.freedesktop.login1.Session",
                        "SetBrightness",
                        "ssu",
                        "backlight",
                        &dev_name,
                        &raw_str,
                    ],
                ) {
                    applied = true;
                }
            }
        }
        if applied {
            return Ok(());
        }
    }
    // Legacy GNOME SettingsDaemon D-Bus fallback (older GNOME versions).
    let val_str = val.to_string();
    if run_ok(
        "busctl",
        &[
            "--user",
            "set-property",
            "org.gnome.SettingsDaemon.Power",
            "/org/gnome/SettingsDaemon/Power",
            "org.gnome.SettingsDaemon.Power.Screen",
            "Brightness",
            "i",
            &val_str,
        ],
    ) {
        return Ok(());
    }
    Err("Could not set brightness (install brightnessctl or check permissions)".into())
}

#[cfg(target_os = "linux")]
fn read_wifi() -> Option<bool> {
    if let Some(out) = run_output("nmcli", &["radio", "wifi"]) {
        return match out.as_str() {
            "enabled" => Some(true),
            "disabled" => Some(false),
            _ => None,
        };
    }
    None
}

#[cfg(target_os = "linux")]
fn set_wifi(on: bool) -> Result<(), String> {
    let state = if on { "on" } else { "off" };
    if run_ok("nmcli", &["radio", "wifi", state]) {
        return Ok(());
    }
    let rf = if on { "unblock" } else { "block" };
    if run_ok("rfkill", &[rf, "wifi"]) {
        return Ok(());
    }
    Err("Could not toggle Wi-Fi (nmcli/rfkill unavailable)".into())
}

#[cfg(target_os = "linux")]
fn read_bluetooth() -> Option<bool> {
    if let Some(out) = run_output("bluetoothctl", &["show"]) {
        for line in out.lines() {
            let trimmed = line.trim();
            if let Some(val) = trimmed.strip_prefix("Powered:") {
                return Some(val.trim() == "yes");
            }
        }
    }
    if let Some(out) = run_output("rfkill", &["list", "bluetooth"]) {
        return Some(!out.contains("Soft blocked: yes"));
    }
    None
}

#[cfg(target_os = "linux")]
fn set_bluetooth(on: bool) -> Result<(), String> {
    let state = if on { "on" } else { "off" };
    if run_ok("bluetoothctl", &["power", state]) {
        return Ok(());
    }
    let rf = if on { "unblock" } else { "block" };
    if run_ok("rfkill", &[rf, "bluetooth"]) {
        return Ok(());
    }
    Err("Could not toggle Bluetooth (bluetoothctl/rfkill unavailable)".into())
}

#[cfg(target_os = "linux")]
fn read_dark_mode() -> bool {
    run_output(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "color-scheme"],
    )
    .is_some_and(|s| s.contains("dark"))
}

#[cfg(target_os = "linux")]
fn set_dark_mode(on: bool) -> Result<(), String> {
    let scheme = if on { "prefer-dark" } else { "default" };
    if run_ok(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "color-scheme", scheme],
    ) {
        return Ok(());
    }
    Err("Could not change dark mode (gsettings unavailable)".into())
}

#[cfg(target_os = "macos")]
fn macos_wifi_device() -> Option<String> {
    let out = run_output("networksetup", &["-listallhardwareports"])?;
    let mut is_wifi = false;
    for line in out.lines() {
        let t = line.trim();
        if t.starts_with("Hardware Port:") {
            is_wifi = t.contains("Wi-Fi") || t.contains("AirPort");
        } else if is_wifi
            && let Some(dev) = t.strip_prefix("Device:")
        {
            return Some(dev.trim().to_string());
        }
    }
    Some("en0".to_string())
}

#[cfg(target_os = "macos")]
fn read_volume() -> (u8, bool) {
    let vol = run_output("osascript", &["-e", "output volume of (get volume settings)"])
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(50)
        .min(100);
    let muted = run_output("osascript", &["-e", "output muted of (get volume settings)"])
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("true"));
    (vol, muted)
}

#[cfg(target_os = "macos")]
fn set_volume(vol: u8) -> Result<(), String> {
    let script = format!("set volume output volume {}", vol.min(100));
    if run_ok("osascript", &["-e", &script]) {
        Ok(())
    } else {
        Err("Could not set volume via osascript".into())
    }
}

#[cfg(target_os = "macos")]
fn toggle_mute() -> Result<(), String> {
    if run_ok(
        "osascript",
        &[
            "-e",
            "set volume output muted (not (output muted of (get volume settings)))",
        ],
    ) {
        Ok(())
    } else {
        Err("Could not toggle mute via osascript".into())
    }
}

#[cfg(target_os = "macos")]
fn read_brightness() -> Option<u8> {
    let out = run_output("brightness", &["-l"])?;
    for line in out.lines() {
        if let Some(rest) = line.split("brightness ").nth(1)
            && let Ok(v) = rest.trim().parse::<f32>()
        {
            return Some((v * 100.0).round().clamp(0.0, 100.0) as u8);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn set_brightness(val: u8) -> Result<(), String> {
    let level = format!("{:.2}", val.min(100) as f32 / 100.0);
    if run_ok("brightness", &[&level]) {
        Ok(())
    } else {
        Err("Could not set brightness (install `brightness` via Homebrew)".into())
    }
}

#[cfg(target_os = "macos")]
fn read_wifi() -> Option<bool> {
    let dev = macos_wifi_device()?;
    let out = run_output("networksetup", &["-getairportpower", &dev])?;
    if out.ends_with("On") {
        Some(true)
    } else if out.ends_with("Off") {
        Some(false)
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn set_wifi(on: bool) -> Result<(), String> {
    let dev = macos_wifi_device().unwrap_or_else(|| "en0".to_string());
    let state = if on { "on" } else { "off" };
    if run_ok("networksetup", &["-setairportpower", &dev, state]) {
        Ok(())
    } else {
        Err("Could not toggle Wi-Fi via networksetup".into())
    }
}

#[cfg(target_os = "macos")]
fn read_bluetooth() -> Option<bool> {
    let out = run_output("blueutil", &["--power"])?;
    match out.trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn set_bluetooth(on: bool) -> Result<(), String> {
    let state = if on { "1" } else { "0" };
    if run_ok("blueutil", &["--power", state]) {
        Ok(())
    } else {
        Err("Could not toggle Bluetooth (install `blueutil` via Homebrew)".into())
    }
}

#[cfg(target_os = "macos")]
fn read_dark_mode() -> bool {
    run_output("defaults", &["read", "-g", "AppleInterfaceStyle"])
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("dark"))
}

#[cfg(target_os = "macos")]
fn set_dark_mode(on: bool) -> Result<(), String> {
    let script = format!(
        "tell app \"System Events\" to tell appearance preferences to set dark mode to {}",
        if on { "true" } else { "false" }
    );
    if run_ok("osascript", &["-e", &script]) {
        Ok(())
    } else {
        Err("Could not change dark mode via osascript".into())
    }
}

#[cfg(target_os = "windows")]
fn run_powershell(script: &str) -> Option<String> {
    run_output(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}

#[cfg(target_os = "windows")]
fn run_powershell_ok(script: &str) -> bool {
    run_ok(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}

#[cfg(target_os = "windows")]
const WIN_AUDIO_CS: &str = r#"
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {
    int f(); int g(); int h(); int i();
    int SetMasterVolumeLevelScalar(float fLevel, Guid pguidEventContext);
    int j();
    int GetMasterVolumeLevelScalar(out float pfLevel);
    int k(); int l(); int m(); int n();
    int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, Guid pguidEventContext);
    int GetMute(out bool pbMute);
}
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
    int Activate(ref Guid id, int clsCtx, int activationParams, out IAudioEndpointVolume aev);
}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
    int f();
    int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorComObject { }
public class WinAudio {
    static IAudioEndpointVolume GetVol() {
        var e = new MMDeviceEnumeratorComObject() as IMMDeviceEnumerator;
        IMMDevice dev; e.GetDefaultAudioEndpoint(0, 1, out dev);
        var iid = typeof(IAudioEndpointVolume).GUID;
        IAudioEndpointVolume aev; dev.Activate(ref iid, 23, 0, out aev);
        return aev;
    }
    public static float GetLevel() { float v; GetVol().GetMasterVolumeLevelScalar(out v); return v; }
    public static void SetLevel(float v) { GetVol().SetMasterVolumeLevelScalar(v, Guid.Empty); }
    public static bool GetMute() { bool m; GetVol().GetMute(out m); return m; }
    public static void ToggleMute() { var a = GetVol(); bool m; a.GetMute(out m); a.SetMute(!m, Guid.Empty); }
}
'@
"#;

#[cfg(target_os = "windows")]
fn read_volume() -> (u8, bool) {
    let script = format!(
        "{WIN_AUDIO_CS}; \"$([int][Math]::Round([WinAudio]::GetLevel() * 100)) $([WinAudio]::GetMute())\""
    );
    if let Some(out) = run_powershell(&script) {
        let mut parts = out.split_whitespace();
        let vol = parts
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(50)
            .min(100);
        let muted = parts
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("true"));
        return (vol, muted);
    }
    (50, false)
}

#[cfg(target_os = "windows")]
fn set_volume(vol: u8) -> Result<(), String> {
    let scalar = vol.min(100) as f32 / 100.0;
    let script = format!("{WIN_AUDIO_CS}; [WinAudio]::SetLevel({scalar:.2})");
    if run_powershell_ok(&script) {
        Ok(())
    } else {
        Err("Could not set volume via Windows CoreAudio".into())
    }
}

#[cfg(target_os = "windows")]
fn toggle_mute() -> Result<(), String> {
    let script = format!("{WIN_AUDIO_CS}; [WinAudio]::ToggleMute()");
    if run_powershell_ok(&script) {
        Ok(())
    } else {
        Err("Could not toggle mute via Windows CoreAudio".into())
    }
}

#[cfg(target_os = "windows")]
fn read_brightness() -> Option<u8> {
    run_powershell("(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness).CurrentBrightness")
        .and_then(|s| s.lines().next().and_then(|l| l.trim().parse::<u8>().ok()))
        .map(|v| v.min(100))
}

#[cfg(target_os = "windows")]
fn set_brightness(val: u8) -> Result<(), String> {
    let v = val.min(100);
    let script = format!(
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods).WmiSetBrightness(1, {v})"
    );
    if run_powershell_ok(&script) {
        Ok(())
    } else {
        Err("Could not set brightness via WMI".into())
    }
}

#[cfg(target_os = "windows")]
fn win_radio_script(kind: &str, set_state: Option<bool>) -> String {
    let action = match set_state {
        Some(true) => "Await ($r.SetStateAsync('On')) ([Windows.Devices.Radios.RadioAccessStatus]) | Out-Null; 'On'",
        Some(false) => "Await ($r.SetStateAsync('Off')) ([Windows.Devices.Radios.RadioAccessStatus]) | Out-Null; 'Off'",
        None => "$r.State",
    };
    format!(
        r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
function Await($WinRtTask, $ResultType) {{
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}
[Windows.Devices.Radios.Radio,Windows.System.Devices,ContentType=WindowsRuntime] | Out-Null
$radios = Await ([Windows.Devices.Radios.Radio]::GetRadiosAsync()) ([System.Collections.Generic.IReadOnlyList[Windows.Devices.Radios.Radio]])
$r = $radios | Where-Object {{ $_.Kind -eq '{kind}' }} | Select-Object -First 1
if ($r) {{ {action} }}
"#
    )
}

#[cfg(target_os = "windows")]
fn read_wifi() -> Option<bool> {
    let out = run_powershell(&win_radio_script("WiFi", None))?;
    match out.trim() {
        "On" => Some(true),
        "Off" => Some(false),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn set_wifi(on: bool) -> Result<(), String> {
    if run_powershell_ok(&win_radio_script("WiFi", Some(on))) {
        Ok(())
    } else {
        Err("Could not toggle Wi-Fi via WinRT Radio API".into())
    }
}

#[cfg(target_os = "windows")]
fn read_bluetooth() -> Option<bool> {
    let out = run_powershell(&win_radio_script("Bluetooth", None))?;
    match out.trim() {
        "On" => Some(true),
        "Off" => Some(false),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn set_bluetooth(on: bool) -> Result<(), String> {
    if run_powershell_ok(&win_radio_script("Bluetooth", Some(on))) {
        Ok(())
    } else {
        Err("Could not toggle Bluetooth via WinRT Radio API".into())
    }
}

#[cfg(target_os = "windows")]
fn read_dark_mode() -> bool {
    run_powershell("(Get-ItemProperty -Path 'HKCU:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize' -Name AppsUseLightTheme).AppsUseLightTheme")
        .is_some_and(|s| s.trim() == "0")
}

#[cfg(target_os = "windows")]
fn set_dark_mode(on: bool) -> Result<(), String> {
    let val = if on { 0 } else { 1 };
    let script = format!(
        "Set-ItemProperty -Path 'HKCU:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize' -Name AppsUseLightTheme -Value {val}; Set-ItemProperty -Path 'HKCU:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize' -Name SystemUsesLightTheme -Value {val}"
    );
    if run_powershell_ok(&script) {
        Ok(())
    } else {
        Err("Could not change Windows theme registry setting".into())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn read_volume() -> (u8, bool) {
    (50, false)
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn set_volume(_: u8) -> Result<(), String> {
    Err("System controls are not implemented for this platform".into())
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn toggle_mute() -> Result<(), String> {
    Err("System controls are not implemented for this platform".into())
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn read_brightness() -> Option<u8> {
    None
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn set_brightness(_: u8) -> Result<(), String> {
    Err("System controls are not implemented for this platform".into())
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn read_wifi() -> Option<bool> {
    None
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn set_wifi(_: bool) -> Result<(), String> {
    Err("System controls are not implemented for this platform".into())
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn read_bluetooth() -> Option<bool> {
    None
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn set_bluetooth(_: bool) -> Result<(), String> {
    Err("System controls are not implemented for this platform".into())
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn read_dark_mode() -> bool {
    false
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn set_dark_mode(_: bool) -> Result<(), String> {
    Err("System controls are not implemented for this platform".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_volume_and_brightness_commands() {
        assert_eq!(
            parse_system_command("set volume to 20").map(|t| t.0),
            Some(SystemCommand::SetVolume(20))
        );
        assert_eq!(
            parse_system_command("set vol 45%").map(|t| t.0),
            Some(SystemCommand::SetVolume(45))
        );
        assert_eq!(
            parse_system_command("vol 120").map(|t| t.0),
            Some(SystemCommand::SetVolume(100))
        );
        assert_eq!(
            parse_system_command("set brightness to 75").map(|t| t.0),
            Some(SystemCommand::SetBrightness(75))
        );
        assert_eq!(
            parse_system_command("bright 30").map(|t| t.0),
            Some(SystemCommand::SetBrightness(30))
        );
    }

    #[test]
    fn parses_toggle_commands() {
        assert_eq!(
            parse_system_command("turn off bluetooth").map(|t| t.0),
            Some(SystemCommand::SetBluetooth(false))
        );
        assert_eq!(
            parse_system_command("turn on wifi").map(|t| t.0),
            Some(SystemCommand::SetWifi(true))
        );
        assert_eq!(
            parse_system_command("turn off dark mode").map(|t| t.0),
            Some(SystemCommand::SetDarkMode(false))
        );
        assert_eq!(
            parse_system_command("light mode").map(|t| t.0),
            Some(SystemCommand::SetDarkMode(false))
        );
        assert_eq!(
            parse_system_command("dark mode").map(|t| t.0),
            Some(SystemCommand::ToggleDarkMode)
        );
        assert_eq!(
            parse_system_command("mute").map(|t| t.0),
            Some(SystemCommand::ToggleMute)
        );
    }

    #[test]
    fn provider_exposes_sys_page() {
        let p = SystemControlProvider::new();
        let res = p.search(&Query::new("sys", 10));
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].actions, vec![Action::OpenSystemControls]);

        let res2 = p.search(&Query::new("sys set vol 25", 10));
        assert_eq!(res2.len(), 1);
        assert_eq!(res2[0].actions, vec![Action::SystemControl(SystemCommand::SetVolume(25))]);
    }
}
