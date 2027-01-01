use anyhow::Result;
use std::path::Path;
use std::process::Command;

/// Open a file or directory using the OS default application.
pub fn open_path(path: &Path) -> Result<()> {
    open::that_detached(path)?;
    Ok(())
}

/// Reveal a file inside its parent folder (uses freedesktop FileManager1 on Linux when available).
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        let uri = format!("file://{}", path.display());
        let status = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("['{uri}']"),
                "",
            ])
            .output();
        if let Ok(out) = status
            && out.status.success()
        {
            return Ok(());
        }
    }

    let parent = path.parent().unwrap_or(path);
    open::that_detached(parent)?;
    Ok(())
}
