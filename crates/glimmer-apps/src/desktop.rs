use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub keywords: Vec<String>,
    pub exec: String,
    pub icon_name: Option<String>,
    pub icon_path: Option<PathBuf>,
    pub terminal: bool,
    pub desktop_file: Option<PathBuf>,
}

impl AppEntry {
    pub fn search_text(&self) -> String {
        if self.keywords.is_empty() && self.subtitle.is_empty() {
            self.name.clone()
        } else {
            format!(
                "{} {} {}",
                self.name,
                self.subtitle,
                self.keywords.join(" ")
            )
        }
    }
}

/// Default XDG `.desktop` search directories in precedence order (user overrides system).
pub fn default_app_dirs() -> Vec<PathBuf> {
    let mut dirs_out = Vec::new();

    #[cfg(target_os = "linux")]
    {
        if let Some(data_home) = dirs::data_local_dir() {
            dirs_out.push(data_home.join("applications"));
            dirs_out.push(data_home.join("flatpak/exports/share/applications"));
        }

        if let Ok(xdg_dirs) = std::env::var("XDG_DATA_DIRS") {
            for entry in xdg_dirs.split(':').filter(|s| !s.is_empty()) {
                dirs_out.push(PathBuf::from(entry).join("applications"));
            }
        } else {
            dirs_out.push(PathBuf::from("/usr/local/share/applications"));
            dirs_out.push(PathBuf::from("/usr/share/applications"));
        }

        dirs_out.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
        dirs_out.push(PathBuf::from("/var/lib/snapd/desktop/applications"));
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            dirs_out.push(home.join("Applications"));
        }
        dirs_out.push(PathBuf::from("/Applications"));
        dirs_out.push(PathBuf::from("/System/Applications"));
        dirs_out.push(PathBuf::from("/System/Cryptexes/App/System/Applications"));
        dirs_out.push(PathBuf::from("/System/Library/CoreServices/Applications"));
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs_out.push(
                PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"),
            );
        }
        if let Some(program_data) = std::env::var_os("PROGRAMDATA") {
            dirs_out.push(
                PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu\Programs"),
            );
        }
    }

    dirs_out
}

/// Scan the given application directories and return deduplicated `AppEntry` items.
pub fn scan_app_dirs(dirs_list: &[PathBuf]) -> Vec<AppEntry> {
    let mut seen_ids = HashSet::new();
    let mut apps = Vec::new();

    for dir in dirs_list {
        if !dir.is_dir() {
            continue;
        }
        #[cfg(target_os = "macos")]
        {
            scan_macos_dir(dir, &mut seen_ids, &mut apps);
        }
        #[cfg(target_os = "windows")]
        {
            scan_windows_dir(dir, dir, &mut seen_ids, &mut apps);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            scan_desktop_dir(dir, dir, &mut seen_ids, &mut apps);
        }
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn scan_desktop_dir(
    root: &Path,
    dir: &Path,
    seen_ids: &mut HashSet<String>,
    apps: &mut Vec<AppEntry>,
) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };

    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_desktop_dir(root, &path, seen_ids, apps);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }

        let id = path
            .strip_prefix(root)
            .ok()
            .map(|rel| rel.to_string_lossy().replace('/', "-"))
            .unwrap_or_else(|| {
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });

        if id.is_empty() || !seen_ids.insert(id.clone()) {
            continue;
        }

        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(app) = parse_desktop_entry(&id, &path, &content) {
            apps.push(app);
        }
    }
}

#[cfg(any(test, target_os = "macos"))]
fn scan_macos_dir(dir: &Path, seen_ids: &mut HashSet<String>, apps: &mut Vec<AppEntry>) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let is_app = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("app"));
        if is_app {
            let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let id = format!("{}.app", name.to_lowercase());
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            apps.push(AppEntry {
                id,
                name: name.clone(),
                subtitle: "Application".to_string(),
                keywords: Vec::new(),
                exec: name,
                icon_name: None,
                icon_path: None,
                terminal: false,
                desktop_file: Some(path),
            });
        } else {
            // Recurse into folders like Utilities without descending into `.app` bundles.
            scan_macos_dir(&path, seen_ids, apps);
        }
    }
}

#[cfg(any(test, target_os = "windows"))]
fn scan_windows_dir(
    root: &Path,
    dir: &Path,
    seen_ids: &mut HashSet<String>,
    apps: &mut Vec<AppEntry>,
) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_windows_dir(root, &path, seen_ids, apps);
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("lnk") && !ext.eq_ignore_ascii_case("url") {
            continue;
        }
        let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let id = path
            .strip_prefix(root)
            .ok()
            .map(|rel| rel.to_string_lossy().replace('\\', "/").to_lowercase())
            .unwrap_or_else(|| format!("{}.{}", name.to_lowercase(), ext.to_lowercase()));
        if !seen_ids.insert(id.clone()) {
            continue;
        }

        let subtitle = path
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .filter(|rel| !rel.as_os_str().is_empty())
            .map(|rel| rel.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Application".to_string());

        let exec = path.to_string_lossy().into_owned();
        apps.push(AppEntry {
            id,
            name,
            subtitle,
            keywords: Vec::new(),
            exec,
            icon_name: None,
            icon_path: None,
            terminal: false,
            desktop_file: Some(path),
        });
    }
}

/// Parse the `[Desktop Entry]` section of a freedesktop `.desktop` file.
pub fn parse_desktop_entry(id: &str, path: &Path, content: &str) -> Option<AppEntry> {
    let mut in_section = false;
    let mut entry_type: Option<String> = None;
    let mut name: Option<String> = None;
    let mut generic_name: Option<String> = None;
    let mut comment: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut icon_name: Option<String> = None;
    let mut keywords: Vec<String> = Vec::new();
    let mut terminal = false;
    let mut no_display = false;
    let mut hidden = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line == "[Desktop Entry]";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        match key {
            "Type" => entry_type = Some(value.to_string()),
            "Name" => name = Some(value.to_string()),
            "GenericName" => generic_name = Some(value.to_string()),
            "Comment" => comment = Some(value.to_string()),
            "Exec" => exec = Some(value.to_string()),
            "Icon" => icon_name = Some(value.to_string()),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            "Keywords" => {
                keywords = value
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect();
            }
            _ => {}
        }
    }

    if entry_type.as_deref() != Some("Application") || no_display || hidden {
        return None;
    }

    let name = name?;
    let exec = exec?;
    if name.is_empty() || exec.is_empty() {
        return None;
    }

    let subtitle = generic_name
        .or(comment)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Application".to_string());

    Some(AppEntry {
        id: id.to_string(),
        name,
        subtitle,
        keywords,
        exec,
        icon_name: icon_name.filter(|s| !s.is_empty()),
        icon_path: None,
        terminal,
        desktop_file: Some(path.to_path_buf()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_valid_desktop_entry_and_skips_hidden() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("firefox.desktop");
        let valid = r#"
[Desktop Entry]
Type=Application
Name=Firefox
GenericName=Web Browser
Comment=Browse the World Wide Web
Exec=firefox %u
Icon=firefox
Keywords=Internet;Browser;Web;
Terminal=false

[Desktop Action new-window]
Name=New Window
Exec=firefox --new-window
"#;
        let parsed = parse_desktop_entry("firefox.desktop", &path, valid).unwrap();
        assert_eq!(parsed.name, "Firefox");
        assert_eq!(parsed.subtitle, "Web Browser");
        assert_eq!(parsed.exec, "firefox %u");
        assert_eq!(parsed.keywords, vec!["Internet", "Browser", "Web"]);
        assert!(!parsed.terminal);

        let hidden = "[Desktop Entry]\nType=Application\nName=Secret\nExec=secret\nNoDisplay=true\n";
        assert!(parse_desktop_entry("secret.desktop", &path, hidden).is_none());
    }

    #[test]
    fn higher_precedence_dir_wins_on_duplicate_id() {
        let user_dir = tempdir().unwrap();
        let sys_dir = tempdir().unwrap();

        fs::write(
            user_dir.path().join("app.desktop"),
            "[Desktop Entry]\nType=Application\nName=User App\nExec=user-app\n",
        )
        .unwrap();
        fs::write(
            sys_dir.path().join("app.desktop"),
            "[Desktop Entry]\nType=Application\nName=System App\nExec=sys-app\n",
        )
        .unwrap();

        let apps = scan_app_dirs(&[user_dir.path().to_path_buf(), sys_dir.path().to_path_buf()]);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "User App");
    }

    #[test]
    fn scans_macos_app_bundles_recursively_without_descending_into_bundles() {
        let dir = tempdir().unwrap();
        let safari = dir.path().join("Safari.app");
        let nested_inside_bundle = safari.join("Contents/Helpers/Helper.app");
        let terminal = dir.path().join("Utilities/Terminal.app");
        fs::create_dir_all(&nested_inside_bundle).unwrap();
        fs::create_dir_all(&terminal).unwrap();

        let mut seen = HashSet::new();
        let mut apps = Vec::new();
        scan_macos_dir(dir.path(), &mut seen, &mut apps);

        let names: HashSet<_> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, HashSet::from(["Safari", "Terminal"]));
    }

    #[test]
    fn scans_windows_start_menu_shortcuts() {
        let dir = tempdir().unwrap();
        let vscode = dir.path().join("Visual Studio Code");
        fs::create_dir_all(&vscode).unwrap();
        fs::write(dir.path().join("Notepad.lnk"), b"").unwrap();
        fs::write(vscode.join("Visual Studio Code.lnk"), b"").unwrap();
        fs::write(dir.path().join("Docs.url"), b"").unwrap();
        fs::write(dir.path().join("readme.txt"), b"").unwrap();

        let mut seen = HashSet::new();
        let mut apps = Vec::new();
        scan_windows_dir(dir.path(), dir.path(), &mut seen, &mut apps);

        let mut names: Vec<_> = apps.iter().map(|a| (a.name.as_str(), a.subtitle.as_str())).collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                ("Docs", "Application"),
                ("Notepad", "Application"),
                ("Visual Studio Code", "Visual Studio Code"),
            ]
        );
    }
}
