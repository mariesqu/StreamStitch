use std::path::{Path, PathBuf};

use crate::core::error::AppError;
use crate::core::m4s::fix_m4s_to_tempfile;
use crate::core::process::{self, CancelToken};
use crate::core::tools::Tools;
use crate::engine::{Emit, Event};

#[derive(Debug, Clone)]
pub struct MergeOptions {
    pub video_path: PathBuf,
    pub audio_path: PathBuf,
    pub output_path: PathBuf,
    pub fix_headers: bool,
}

/// Merges a video and an audio file. Returns the size of the result in MB.
pub fn merge(
    tools: &Tools,
    options: &MergeOptions,
    cancel: &CancelToken,
    emit: Emit,
) -> Result<f64, AppError> {
    let ffmpeg = tools.ffmpeg.as_deref().ok_or(AppError::FfmpegNotFound)?;

    // The fixed copies are deleted when these go out of scope.
    let mut fixed_video = None;
    let mut fixed_audio = None;
    if options.fix_headers {
        // A file that cannot be read is left to ffmpeg, which reports it.
        fixed_video = fix_m4s_to_tempfile(&options.video_path).ok().flatten();
        if fixed_video.is_some() {
            emit(Event::Log("Fixing video M4S header...".to_string()));
        }
        fixed_audio = fix_m4s_to_tempfile(&options.audio_path).ok().flatten();
        if fixed_audio.is_some() {
            emit(Event::Log("Fixing audio M4S header...".to_string()));
        }
    }

    emit(Event::Log("Running FFmpeg merge...".to_string()));

    run_ffmpeg(
        ffmpeg,
        fixed_video
            .as_ref()
            .map_or(&options.video_path, |f| f.path()),
        fixed_audio
            .as_ref()
            .map_or(&options.audio_path, |f| f.path()),
        &options.output_path,
        cancel,
        emit,
    )
}

/// Copies both streams into `output`. Returns its size in MB.
pub(super) fn run_ffmpeg(
    ffmpeg: &Path,
    video: &Path,
    audio: &Path,
    output: &Path,
    cancel: &CancelToken,
    emit: Emit,
) -> Result<f64, AppError> {
    let mut args = vec!["-i".into(), video.into(), "-i".into(), audio.into()];
    args.extend(["-c:v", "copy", "-c:a", "copy", "-shortest", "-y"].map(Into::into));
    args.push(output.into());

    let code = process::run(ffmpeg, &args, cancel, &mut |_, line| emit(Event::Log(line)))?;
    if code != 0 {
        return Err(AppError::ProcessFailed(
            code,
            "FFmpeg merge failed".to_string(),
        ));
    }

    Ok(std::fs::metadata(output)
        .map(|m| m.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0))
}
