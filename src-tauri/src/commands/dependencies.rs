use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
pub struct DependencyStatus {
    pub ytdlp: bool,
    pub ffmpeg: bool,
}

fn check_tool(name: &str) -> bool {
    let mut cmd = Command::new(name);
    cmd.arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    cmd.status().is_ok()
}

fn get_resource_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().resource_dir().ok()
}

fn find_sidecar(app: &AppHandle, name: &str) -> Option<PathBuf> {
    let resource_dir = get_resource_dir(app)?;
    let sidecar_path = resource_dir.join("binaries").join(name);
    if sidecar_path.exists() {
        return Some(sidecar_path);
    }
    #[cfg(target_os = "windows")]
    {
        let exe_path = resource_dir.join("binaries").join(format!("{}.exe", name));
        if exe_path.exists() {
            return Some(exe_path);
        }
    }
    None
}

/// Get the path to a tool, checking sidecar first, then system PATH.
pub fn resolve_tool(app: &AppHandle, name: &str) -> Option<String> {
    if let Some(path) = find_sidecar(app, name) {
        return Some(path.to_string_lossy().to_string());
    }
    if check_tool(name) {
        return Some(name.to_string());
    }
    None
}

#[tauri::command]
pub fn check_dependencies(app: AppHandle) -> DependencyStatus {
    let ytdlp = find_sidecar(&app, "yt-dlp").is_some() || check_tool("yt-dlp");
    let ffmpeg = find_sidecar(&app, "ffmpeg").is_some() || check_tool("ffmpeg");

    DependencyStatus { ytdlp, ffmpeg }
}
