//! Desktop helpers, including an opt-in path for Linux applications running in WSL.

use std::path::PathBuf;

pub fn open_url(url: &str, wsl_integration: bool) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    if wsl_integration {
        return open::with_detached(url, "xdg-open");
    }
    let _ = wsl_integration;
    open::that_detached(url)
}

pub fn pick_folder(title: &str, wsl_integration: bool) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "linux")]
    if wsl_integration {
        use std::os::unix::ffi::OsStringExt;
        let output = std::process::Command::new("zenity")
            .env("GTK_USE_PORTAL", "0")
            .args(["--file-selection", "--directory", "--title", title])
            .output()
            .map_err(|e| format!("Could not start zenity: {e}. Install zenity in Linux."))?;
        if output.status.code() == Some(1) {
            return Ok(None);
        }
        if !output.status.success() {
            return Err(format!(
                "Folder selector failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let mut path = output.stdout;
        if path.last() == Some(&b'\n') {
            path.pop();
        }
        return if path.is_empty() {
            Err("Folder selector returned an empty path".to_owned())
        } else {
            Ok(Some(PathBuf::from(std::ffi::OsString::from_vec(path))))
        };
    }
    let _ = wsl_integration;
    Ok(rfd::FileDialog::new().set_title(title).pick_folder())
}
