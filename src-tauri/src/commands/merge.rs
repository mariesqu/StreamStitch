use std::sync::atomic::Ordering;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::commands::dependencies::resolve_tool;
use crate::error::AppError;
use crate::m4s::fix_m4s_to_tempfile;
use crate::process::spawn_streaming;
use crate::AppState;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeOptions {
    pub video_path: String,
    pub audio_path: String,
    pub output_path: String,
    pub fix_headers: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeResult {
    pub size_mb: f64,
}

#[derive(Clone, serde::Serialize)]
struct LinePayload {
    line: String,
}

#[tauri::command]
pub fn merge_files(
    app: AppHandle,
    state: State<'_, AppState>,
    options: MergeOptions,
) -> Result<MergeResult, AppError> {
    let ffmpeg = resolve_tool(&app, "ffmpeg").ok_or(AppError::FfmpegNotFound)?;

    state.cancel_flag.lock().unwrap().store(false, Ordering::Relaxed);
    let cancel_flag = state.cancel_flag.lock().unwrap().clone();

    let mut actual_video = options.video_path.clone();
    let mut actual_audio = options.audio_path.clone();

    // Hold temp files in scope so they don't get deleted
    let _tmp_video;
    let _tmp_audio;

    if options.fix_headers {
        let video_path = std::path::Path::new(&options.video_path);
        let audio_path = std::path::Path::new(&options.audio_path);

        if let Ok(Some(tmp)) = fix_m4s_to_tempfile(video_path) {
            let _ = app.emit("merge-output", LinePayload {
                line: "Fixing video M4S header...".to_string(),
            });
            actual_video = tmp.path().to_string_lossy().to_string();
            _tmp_video = Some(tmp);
        } else {
            _tmp_video = None;
        }

        if let Ok(Some(tmp)) = fix_m4s_to_tempfile(audio_path) {
            let _ = app.emit("merge-output", LinePayload {
                line: "Fixing audio M4S header...".to_string(),
            });
            actual_audio = tmp.path().to_string_lossy().to_string();
            _tmp_audio = Some(tmp);
        } else {
            _tmp_audio = None;
        }
    } else {
        _tmp_video = None;
        _tmp_audio = None;
    }

    let _ = app.emit("merge-output", LinePayload {
        line: "Running FFmpeg merge...".to_string(),
    });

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
        options.output_path.clone(),
    ];

    let exit_code = spawn_streaming(&app, &ffmpeg, &args, cancel_flag, "merge-output")?;

    if exit_code != 0 {
        return Err(AppError::ProcessFailed(
            exit_code,
            "FFmpeg merge failed".to_string(),
        ));
    }

    let size = std::fs::metadata(&options.output_path)
        .map(|m| m.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);

    Ok(MergeResult { size_mb: size })
}
