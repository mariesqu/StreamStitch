use std::path::Path;

use crate::core::cache_scanner::CachePair;
use crate::core::error::AppError;
use crate::core::m4s::fix_m4s_to_tempfile;
use crate::core::process::CancelToken;
use crate::core::tools::Tools;
use crate::engine::merge::run_ffmpeg;
use crate::engine::{Emit, Event};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchResult {
    pub ok: u32,
    pub failed: u32,
}

/// Merges each pair into `<output_folder>/<title>.mp4`. A pair that fails does
/// not stop the batch.
pub fn batch_merge(
    tools: &Tools,
    pairs: &[CachePair],
    output_folder: &Path,
    cancel: &CancelToken,
    emit: Emit,
) -> Result<BatchResult, AppError> {
    let ffmpeg = tools.ffmpeg.as_deref().ok_or(AppError::FfmpegNotFound)?;
    std::fs::create_dir_all(output_folder)?;

    let total = pairs.len() as u32;
    let mut result = BatchResult { ok: 0, failed: 0 };

    for (current, pair) in (1..).zip(pairs) {
        if cancel.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        emit(Event::Log(format!("[{current}/{total}] {}", pair.title)));

        // The fixed copies are deleted when these go out of scope.
        let video = fix_m4s_to_tempfile(&pair.video_path).ok().flatten();
        let audio = fix_m4s_to_tempfile(&pair.audio_path).ok().flatten();
        let merged = run_ffmpeg(
            ffmpeg,
            video.as_ref().map_or(&pair.video_path, |f| f.path()),
            audio.as_ref().map_or(&pair.audio_path, |f| f.path()),
            &output_folder.join(format!("{}.mp4", safe_name(&pair.title))),
            cancel,
            emit,
        );
        if matches!(merged, Err(AppError::Cancelled)) {
            return Err(AppError::Cancelled);
        }

        emit(Event::BatchProgress {
            current,
            total,
            title: pair.title.clone(),
            ok: merged.is_ok(),
        });
        match merged {
            Ok(size) => {
                result.ok += 1;
                emit(Event::Log(format!("  Done ({size:.1} MB)")));
            }
            Err(_) => {
                result.failed += 1;
                emit(Event::Log("  Failed".to_string()));
            }
        }
    }

    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    Ok(result)
}

pub(super) fn safe_name(title: &str) -> String {
    title
        .chars()
        .map(|c| match c {
            ' ' | '-' | '_' | '.' => c,
            c if c.is_alphanumeric() => c,
            _ => '_',
        })
        .collect()
}
