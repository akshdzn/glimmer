# Glimmer

A fast, keyboard-first desktop launcher written in **Rust** with **GPUI**, inspired by Raycast.

- Starts minimized to the system tray with app & file indexes warm in memory
- Fast fuzzy **app search & launch** across Linux (`.desktop` / Flatpak / Snap), macOS (`.app`), and Windows (`.lnk` / `.url`) with persistent launch-count prioritization
- Native app icons resolved in the background with embedded **Solar** bold-duotone SVG fallbacks and file/command icons
- Fast fuzzy file search powered by `ignore` + `nucleo`
- Built-in **Settings** pane (in-window, fully keyboard-traversable) with **System / Light / Dark** theme selector and optional **Blur** mode
- Powered by [`sonorahq/gpui`](https://github.com/sonorahq/gpui) with squircle corners, smooth sliding selection pill, bottom edge fade, and compact-to-expanded search bar animation
- Desktop-agnostic global hotkeys on Linux via `xdg-desktop-portal` (`GlobalShortcuts`), and `rdev` on macOS/Windows

## Project Structure

- `crates/glimmer-core` — Domain types, `SearchProvider` trait, `ProviderRegistry`, hotkey model, theme modes, and TOML config
- `crates/glimmer-apps` — Cross-platform app discovery, icon resolution/caching, detached launch actions, and launch-count persistence
- `crates/glimmer-files` — Background filesystem indexer (`ignore`), fuzzy matcher (`nucleo`), and open/reveal actions
- `crates/glimmer-app` — GPUI frontend (`Launcher` & `Settings` panes), embedded Solar SVG assets, system tray (`ksni` / `tray-icon`), and hotkey backends (`ashpd` / `rdev`)

## Prerequisites

- **Rust** (stable, edition 2024)
- **Linux system libraries** (for GPUI Wayland/X11 + fonts + Vulkan):
  - **Arch:** `sudo pacman -S pkgconf wayland libxkbcommon fontconfig freetype2 vulkan-icd-loader`
  - **Fedora:** `sudo dnf install gcc-c++ clang pkgconf-pkg-config wayland-devel libxkbcommon-devel fontconfig-devel freetype-devel vulkan-loader`
  - **Ubuntu / Debian:** `sudo apt install build-essential clang pkg-config libwayland-dev libxkbcommon-dev libfontconfig-dev libfreetype-dev libvulkan-dev`
- On GNOME Shell, enable the **AppIndicator and KStatusNotifierItem Support** extension to see the tray icon.

## Build & Run

```bash
# Run in debug mode
cargo run -p glimmer-app

# Build an optimized release binary
cargo build --release -p glimmer-app
# Binary: ./target/release/glimmer
```

## Test

```bash
cargo test -p glimmer-core -p glimmer-apps -p glimmer-files
```

## Default Shortcuts

| Key | Action |
|---|---|
| `Super + Shift + Space` | Toggle Glimmer globally (configurable in Settings) |
| `↑` / `↓` | Move selection |
| `↵` | Launch app, open file, or run command |
| `Ctrl + ↵` | Reveal file in file manager |
| `Ctrl + Y` | Copy file path |
| `Ctrl + ,` / `Tab` | Open Settings pane |
| `Esc` | Cancel recording / go back / hide to tray |

Configuration is stored at `~/.config/glimmer/config.toml`.
