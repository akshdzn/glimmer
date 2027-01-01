use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const SUPPORTED_EXTS: &[&str] = &["png", "svg", "webp", "ico", "jpg", "jpeg", "bmp", "gif"];

pub fn is_supported_icon_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| SUPPORTED_EXTS.iter().any(|s| ext.eq_ignore_ascii_case(s)))
}

/// Cross-platform icon resolver built once per app scan so search stays pure in-memory.
#[derive(Default)]
pub struct IconIndex {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    linux_icons: HashMap<String, (u8, PathBuf)>,
}

impl IconIndex {
    pub fn build() -> Self {
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            return Self {
                linux_icons: build_linux_icon_index(),
            };
        }

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            Self {}
        }
    }

    pub fn resolve(&self, icon_name: Option<&str>, desktop_file: Option<&Path>) -> Option<PathBuf> {
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = desktop_file;
            let name = icon_name?.trim();
            if name.is_empty() {
                return None;
            }
            let as_path = Path::new(name);
            if as_path.is_absolute() && is_supported_icon_file(as_path) {
                return Some(as_path.to_path_buf());
            }
            let stem = strip_known_icon_ext(name);
            if let Some((_, path)) = self.linux_icons.get(stem) {
                return Some(path.clone());
            }
            let lower = stem.to_lowercase();
            if let Some((_, path)) = self.linux_icons.get(&lower) {
                return Some(path.clone());
            }
            // Fallback: some apps only provide `<icon>-symbolic.svg`.
            let sym = format!("{lower}-symbolic");
            self.linux_icons.get(&sym).map(|(_, path)| path.clone())
        }

        #[cfg(target_os = "macos")]
        {
            let _ = icon_name;
            let bundle = desktop_file?;
            resolve_macos_icon(bundle)
        }

        #[cfg(target_os = "windows")]
        {
            let _ = icon_name;
            let shortcut = desktop_file?;
            resolve_windows_icon(shortcut)
        }
    }
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn linux_icon_dirs() -> Vec<PathBuf> {
    let mut dirs_out = Vec::new();
    if let Some(data_home) = dirs::data_local_dir() {
        dirs_out.push(data_home.join("icons"));
        dirs_out.push(data_home.join("flatpak/exports/share/icons"));
    }
    if let Some(home) = dirs::home_dir() {
        dirs_out.push(home.join(".icons"));
    }
    if let Ok(xdg_dirs) = std::env::var("XDG_DATA_DIRS") {
        for entry in xdg_dirs.split(':').filter(|s| !s.is_empty()) {
            dirs_out.push(PathBuf::from(entry).join("icons"));
        }
    } else {
        dirs_out.push(PathBuf::from("/usr/local/share/icons"));
        dirs_out.push(PathBuf::from("/usr/share/icons"));
    }
    dirs_out.push(PathBuf::from("/var/lib/flatpak/exports/share/icons"));
    dirs_out.push(PathBuf::from("/usr/share/pixmaps"));
    dirs_out
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn build_linux_icon_index() -> HashMap<String, (u8, PathBuf)> {
    build_linux_icon_index_from_dirs(&linux_icon_dirs())
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn strip_known_icon_ext(name: &str) -> &str {
    // Only strip actual image extensions so reverse-DNS IDs like `org.gnome.Nautilus`
    // are NOT truncated to `org.gnome`.
    if let Some((stem, ext)) = name.rsplit_once('.')
        && (SUPPORTED_EXTS.iter().any(|s| ext.eq_ignore_ascii_case(s))
            || ext.eq_ignore_ascii_case("xpm"))
    {
        return stem;
    }
    name
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn build_linux_icon_index_from_dirs(dirs_list: &[PathBuf]) -> HashMap<String, (u8, PathBuf)> {
    let mut map: HashMap<String, (u8, PathBuf)> = HashMap::new();

    // Higher number = preferred icon source.
    let size_tiers: &[(&str, u8)] = &[
        ("scalable/apps", 90),
        ("256x256/apps", 85),
        ("128x128/apps", 80),
        ("512x512/apps", 78),
        ("192x192/apps", 76),
        ("96x96/apps", 75),
        ("72x72/apps", 72),
        ("64x64/apps", 70),
        ("1024x1024/apps", 68),
        ("48x48/apps", 65),
        ("44x44/apps", 62),
        ("scalable", 60),
        ("32x32/apps", 55),
        ("24x24/apps", 50),
        ("22x22/apps", 48),
        ("16x16/apps", 40),
        ("apps/scalable", 88),
        ("apps/64", 68),
        ("apps/48", 63),
        ("apps/32", 52),
        ("apps/22", 42),
        ("preferences/22", 35),
        ("symbolic/apps", 20),
    ];

    let preferred_themes = [
        "hicolor",
        "Adwaita",
        "breeze",
        "breeze-dark",
        "Papirus",
        "Papirus-Dark",
    ];

    for root in dirs_list {
        if !root.is_dir() {
            continue;
        }

        // Flat directories like `/usr/share/pixmaps`
        if root.file_name().and_then(|n| n.to_str()) == Some("pixmaps") {
            insert_icons_in_dir(root, 60, &mut map);
            continue;
        }

        for theme in preferred_themes {
            let theme_dir = root.join(theme);
            if !theme_dir.is_dir() {
                continue;
            }
            for (rel, score) in size_tiers {
                let candidate = theme_dir.join(rel);
                if candidate.is_dir() {
                    insert_icons_in_dir(&candidate, *score, &mut map);
                }
            }
        }
    }

    map
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn insert_icons_in_dir(dir: &Path, base_score: u8, map: &mut HashMap<String, (u8, PathBuf)>) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !is_supported_icon_file(&path) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let ext_bonus = match path.extension().and_then(|e| e.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("png") => 2,
            Some(ext) if ext.eq_ignore_ascii_case("svg") => 1,
            _ => 0,
        };
        let score = base_score.saturating_add(ext_bonus);
        let entry_slot = map.entry(stem.to_string()).or_insert((0, path.clone()));
        if score > entry_slot.0 {
            *entry_slot = (score, path.clone());
        }
        let lower_slot = map.entry(stem.to_lowercase()).or_insert((0, path.clone()));
        if score > lower_slot.0 {
            *lower_slot = (score, path);
        }
    }
}

#[cfg(target_os = "macos")]
fn resolve_macos_icon(bundle_path: &Path) -> Option<PathBuf> {
    let resources = bundle_path.join("Contents/Resources");
    if !resources.is_dir() {
        return None;
    }

    let plist_path = bundle_path.join("Contents/Info.plist");
    let icon_stem = fs::read_to_string(&plist_path)
        .ok()
        .and_then(|xml| extract_plist_string(&xml, "CFBundleIconFile"));

    let mut icns_candidate = None;
    if let Some(ref stem) = icon_stem {
        let direct = resources.join(stem);
        if is_supported_icon_file(&direct) {
            return Some(direct);
        }
        let with_png = resources.join(format!("{stem}.png"));
        if is_supported_icon_file(&with_png) {
            return Some(with_png);
        }
        let with_icns = if stem.ends_with(".icns") {
            direct
        } else {
            resources.join(format!("{stem}.icns"))
        };
        if with_icns.is_file() {
            icns_candidate = Some(with_icns);
        }
    }

    if icns_candidate.is_none()
        && let Ok(entries) = fs::read_dir(&resources)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("icns"))
            {
                icns_candidate = Some(p);
                break;
            }
        }
    }

    let icns = icns_candidate?;
    let cache_dir = icon_cache_dir()?;
    fs::create_dir_all(&cache_dir).ok()?;
    let cached_png = cache_dir.join(format!("{:016x}.png", fnv1a_hash(&bundle_path.to_string_lossy())));
    if cached_png.is_file() {
        return Some(cached_png);
    }

    let status = std::process::Command::new("sips")
        .args([
            "-s",
            "format",
            "png",
            "-z",
            "64",
            "64",
            &icns.to_string_lossy(),
            "--out",
            &cached_png.to_string_lossy(),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    if status.success() && cached_png.is_file() {
        Some(cached_png)
    } else {
        None
    }
}

#[cfg(any(test, target_os = "macos"))]
fn extract_plist_string(xml: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let (_, rest) = xml.split_once(&needle)?;
    let (_, after_open) = rest.split_once("<string>")?;
    let (value, _) = after_open.split_once("</string>")?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(target_os = "windows")]
fn resolve_windows_icon(shortcut_path: &Path) -> Option<PathBuf> {
    let cache_dir = icon_cache_dir()?;
    fs::create_dir_all(&cache_dir).ok()?;
    let key = shortcut_path.to_string_lossy();
    let cached_png = cache_dir.join(format!("{:016x}.png", fnv1a_hash(&key)));
    if cached_png.is_file() {
        return Some(cached_png);
    }

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let escaped_src = key.replace('\'', "''");
    let dst_str = cached_png.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Drawing; \
         $ico = [System.Drawing.Icon]::ExtractAssociatedIcon('{escaped_src}'); \
         if ($ico -ne $null) {{ $ico.ToBitmap().Save('{dst_str}', [System.Drawing.Imaging.ImageFormat]::Png); }}"
    );

    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    if status.success() && cached_png.is_file() {
        Some(cached_png)
    } else {
        None
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn icon_cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("glimmer").join("icons"))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn fnv1a_hash(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in input.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn builds_linux_icon_index_and_prefers_higher_resolution() {
        let dir = tempdir().unwrap();
        let low = dir.path().join("icons/hicolor/32x32/apps");
        let high = dir.path().join("icons/hicolor/128x128/apps");
        let pixmaps = dir.path().join("pixmaps");
        fs::create_dir_all(&low).unwrap();
        fs::create_dir_all(&high).unwrap();
        fs::create_dir_all(&pixmaps).unwrap();

        fs::write(low.join("firefox.png"), b"").unwrap();
        fs::write(high.join("firefox.png"), b"").unwrap();
        fs::write(pixmaps.join("custom-app.svg"), b"").unwrap();

        let index = build_linux_icon_index_from_dirs(&[dir.path().join("icons"), pixmaps]);
        let (_, firefox_path) = index.get("firefox").unwrap();
        assert!(firefox_path.ends_with("128x128/apps/firefox.png"));
        let (_, custom_path) = index.get("custom-app").unwrap();
        assert!(custom_path.ends_with("pixmaps/custom-app.svg"));
    }

    #[test]
    fn extracts_plist_icon_name() {
        let xml = r#"
<plist version="1.0">
<dict>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
</dict>
</plist>
"#;
        assert_eq!(
            extract_plist_string(xml, "CFBundleIconFile").as_deref(),
            Some("AppIcon")
        );
    }

    #[test]
    fn preserves_reverse_dns_icon_names_and_handles_symbolic_fallback() {
        let dir = tempdir().unwrap();
        let scalable = dir.path().join("icons/hicolor/scalable/apps");
        let symbolic = dir.path().join("icons/hicolor/symbolic/apps");
        fs::create_dir_all(&scalable).unwrap();
        fs::create_dir_all(&symbolic).unwrap();

        fs::write(scalable.join("org.gnome.Nautilus.svg"), b"").unwrap();
        fs::write(
            symbolic.join("com.github.tchx84.Flatseal-symbolic.svg"),
            b"",
        )
        .unwrap();

        assert_eq!(strip_known_icon_ext("org.gnome.Nautilus"), "org.gnome.Nautilus");
        assert_eq!(strip_known_icon_ext("org.gnome.Nautilus.svg"), "org.gnome.Nautilus");

        let index = IconIndex {
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            linux_icons: build_linux_icon_index_from_dirs(&[dir.path().join("icons")]),
        };

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let nautilus = index.resolve(Some("org.gnome.Nautilus"), None).unwrap();
            assert!(nautilus.ends_with("org.gnome.Nautilus.svg"));

            let flatseal = index
                .resolve(Some("com.github.tchx84.Flatseal"), None)
                .unwrap();
            assert!(flatseal.ends_with("com.github.tchx84.Flatseal-symbolic.svg"));
        }
    }
}
