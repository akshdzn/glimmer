use anyhow::{Context, Result, anyhow};
use std::path::Path;
use std::process::{Command, Stdio};

/// Strip freedesktop Exec field codes (`%f`, `%F`, `%u`, `%U`, `%i`, `%c`, `%k`, etc.)
/// and split into argv tokens honoring single/double quotes and backslash escapes.
pub fn parse_exec(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;

    for ch in exec.chars() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escape = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }

    args.into_iter()
        .filter_map(|arg| {
            if matches!(
                arg.as_str(),
                "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v"
                    | "%m"
            ) {
                None
            } else {
                Some(arg.replace("%%", "%"))
            }
        })
        .collect()
}

/// Launch an application detached from the Glimmer process.
pub fn launch_app(desktop_file: Option<&Path>, exec: &str, terminal: bool) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        // Prefer `gio launch` for .desktop files when not overriding terminal handling,
        // as it handles DBusActivatable, Terminal=true, Flatpak/Snap sandboxes, etc.
        if let Some(path) = desktop_file
            && Command::new("gio")
                .args(["launch", &path.to_string_lossy()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
        {
            return Ok(());
        }

        let argv = parse_exec(exec);
        let (program, rest) = argv
            .split_first()
            .ok_or_else(|| anyhow!("Empty Exec command for application"))?;

        if terminal {
            let term = std::env::var("TERMINAL").unwrap_or_else(|_| "x-terminal-emulator".into());
            let mut cmd = Command::new(&term);
            cmd.arg("-e").arg(program).args(rest);
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .with_context(|| format!("Failed to launch terminal app via {term}"))?;
            return Ok(());
        }

        Command::new(program)
            .args(rest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to launch {program}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = terminal;
        let target = desktop_file
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| exec.to_string());
        Command::new("open")
            .args(["-a", &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to open application {target}"))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let _ = terminal;
        let target = desktop_file
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| exec.to_string());
        Command::new("cmd")
            .args(["/C", "start", "", &target])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to launch {target}"))?;
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (desktop_file, terminal);
        let argv = parse_exec(exec);
        let (program, rest) = argv
            .split_first()
            .ok_or_else(|| anyhow!("Empty Exec command for application"))?;
        Command::new(program)
            .args(rest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to launch {program}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exec_and_strips_field_codes() {
        assert_eq!(
            parse_exec("env FOO=bar /usr/bin/firefox --new-window %U"),
            vec!["env", "FOO=bar", "/usr/bin/firefox", "--new-window"]
        );
        assert_eq!(
            parse_exec("\"/opt/My App/app\" --name=\"Test\" %F"),
            vec!["/opt/My App/app", "--name=Test"]
        );
    }
}
