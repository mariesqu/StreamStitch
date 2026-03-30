use std::sync::atomic::Ordering;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::cache_scanner::{scan_cache_folder, CachePair};
use crate::commands::dependencies::resolve_tool;
use crate::error::AppError;
use crate::m4s::fix_m4s_to_tempfile;
use crate::process::spawn_streaming;
use crate::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    pub ok: u32,
    pub failed: u32,
}

#[derive(Clone, Serialize)]
struct BatchProgress {
    current: u32,
    total: u32,
    title: String,
    status: String,
}

#[derive(Clone, serde::Serialize)]
struct LinePayload {
    line: String,
}

#[tauri::command]
pub fn scan_cache(folder: String) -> Result<Vec<CachePair>, AppError> {
    let path = std::path::Path::new(&folder);
    if !path.is_dir() {
        return Err(AppError::FileNotFound(folder));
    }
    Ok(scan_cache_folder(&folder))
}

#[tauri::command]
pub fn batch_merge(
    app: AppHandle,
    state: State<'_, AppState>,
    pairs: Vec<CachePair>,
    output_folder: String,
) -> Result<BatchResult, AppError> {
    let ffmpeg = resolve_tool(&app, "ffmpeg").ok_or(AppError::FfmpegNotFound)?;

    state.cancel_flag.lock().unwrap().store(false, Ordering::Relaxed);
    let cancel_flag = state.cancel_flag.lock().unwrap().clone();

    std::fs::create_dir_all(&output_folder)?;

    let total = pairs.len() as u32;
    let mut ok = 0u32;
    let mut failed = 0u32;

    for (i, pair) in pairs.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(AppError::Cancelled);
        }

        let _ = app.emit("batch-output", LinePayload {
            line: format!("[{}/{}] {}", i + 1, total, pair.title),
        });

        // Sanitize filename
        let safe_name: String = pair
            .title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let output_path = format!("{}/{}.mp4", output_folder.replace('\\', "/"), safe_name);

        // Fix M4S headers
        let video_path = std::path::Path::new(&pair.video_path);
        let audio_path = std::path::Path::new(&pair.audio_path);

        let mut actual_video = pair.video_path.clone();
        let mut actual_audio = pair.audio_path.clone();
        let _tmp_video;
        let _tmp_audio;

        if let Ok(Some(tmp)) = fix_m4s_to_tempfile(video_path) {
            actual_video = tmp.path().to_string_lossy().to_string();
            _tmp_video = Some(tmp);
        } else {
            _tmp_video = None;
        }

        if let Ok(Some(tmp)) = fix_m4s_to_tempfile(audio_path) {
            actual_audio = tmp.path().to_string_lossy().to_string();
            _tmp_audio = Some(tmp);
        } else {
            _tmp_audio = None;
        }

        let args = vec![
            "-i".to_string(),
            actual_video,
            "-i".to_string(),
            actual_audio,
            "-c:v".to_string(),
            "copy".to_string(),
            "-c:a".to_string(),
            "copy".to_string(),
            "-shortest".to_string(),
            "-y".to_string(),
            output_path.clone(),
        ];

        let cancel = cancel_flag.clone();
        match spawn_streaming(&app, &ffmpeg, &args, cancel, "batch-output") {
            Ok(0) => {
                let size = std::fs::metadata(&output_path)
                    .map(|m| m.len() as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);
                let _ = app.emit("batch-progress", BatchProgress {
                    current: i as u32 + 1,
                    total,
                    title: pair.title.clone(),
                    status: "ok".to_string(),
                });
                let _ = app.emit("batch-output", LinePayload {
                    line: format!("  Done ({:.1} MB)", size),
                });
                ok += 1;
            }
            _ => {
                let _ = app.emit("batch-progress", BatchProgress {
                    current: i as u32 + 1,
                    total,
                    title: pair.title.clone(),
                    status: "failed".to_string(),
                });
                let _ = app.emit("batch-output", LinePayload {
                    line: "  Failed".to_string(),
                });
                failed += 1;
            }
        }
    }

    Ok(BatchResult { ok, failed })
}
