use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::path::Path;

use tempfile::NamedTempFile;

use crate::core::cache_scanner::CachePair;
use crate::core::error::AppError;
use crate::core::m4s::{find_atom_offset, fix_m4s_to_tempfile};
use crate::core::process::{self, CancelToken, Source};
use crate::core::tools::Tools;
use crate::engine::save::size_of;
use crate::engine::{EmitJob, FolderResult, JobEvent, Saved};

/// True when the header of the file has padding, as in some bilibili caches.
pub fn needs_repair(path: &Path) -> bool {
    find_atom_offset(path).is_ok_and(|offset| offset > 0)
}

/// Joins a video and an audio file. Padded headers are repaired in a copy.
pub fn join(
    tools: &Tools,
    video: &Path,
    audio: &Path,
    output: &Path,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<Saved, AppError> {
    let ffmpeg = tools.ffmpeg.as_deref().ok_or(AppError::FfmpegNotFound)?;
    if let Some(folder) = output.parent() {
        std::fs::create_dir_all(folder)?;
    }
    emit(JobEvent::Joining);
    join_files(ffmpeg, video, audio, output, cancel, emit)
}

/// Joins each pair into `<folder>/<title>.mp4`. A pair that fails does not
/// stop the others.
pub fn join_folder(
    tools: &Tools,
    pairs: &[CachePair],
    folder: &Path,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<FolderResult, AppError> {
    let ffmpeg = tools.ffmpeg.as_deref().ok_or(AppError::FfmpegNotFound)?;
    std::fs::create_dir_all(folder)?;

    let mut done = FolderResult { ok: 0, failed: 0 };
    let mut used = HashSet::new();
    for (index, pair) in pairs.iter().enumerate() {
        emit(JobEvent::PairStarted { index });
        let output = folder.join(format!(
            "{}.mp4",
            unused_name(&pair.title, folder, &mut used)
        ));
        let (video, audio) = (&pair.video_path, &pair.audio_path);
        let result = match join_files(ffmpeg, video, audio, &output, cancel, emit) {
            Err(AppError::Cancelled) => return Err(AppError::Cancelled),
            result => result.map_err(|error| error.to_string()),
        };
        match result {
            Ok(_) => done.ok += 1,
            Err(_) => done.failed += 1,
        }
        emit(JobEvent::PairFinished { index, result });
    }

    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }
    Ok(done)
}

fn safe_name(title: &str) -> String {
    title
        .chars()
        .map(|c| match c {
            ' ' | '-' | '_' | '.' => c,
            c if c.is_alphanumeric() => c,
            _ => '_',
        })
        .collect()
}

fn unused_name(title: &str, folder: &Path, used: &mut HashSet<String>) -> String {
    let mut name = safe_name(title);
    if name.trim_matches([' ', '.']).is_empty() {
        name = "Untitled".to_string();
    }
    let mut unused = name.clone();
    let mut number = 2;
    // Windows and macOS do not tell `a` from `A`.
    while !used.insert(unused.to_lowercase()) || folder.join(format!("{unused}.mp4")).exists() {
        unused = format!("{name} ({number})");
        number += 1;
    }
    unused
}

fn join_files(
    ffmpeg: &Path,
    video: &Path,
    audio: &Path,
    output: &Path,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<Saved, AppError> {
    // ffmpeg checks this too, but not when it reads a repaired copy.
    if let Ok(output) = output.canonicalize() {
        let is_output = |input: &Path| input.canonicalize().is_ok_and(|input| input == output);
        if is_output(video) || is_output(audio) {
            let text = "The new file cannot replace one of the two it is made from.";
            return Err(AppError::Other(text.to_string()));
        }
    }

    // The copies are deleted when these go out of scope.
    let new_video = repaired_copy(video, emit)?;
    let new_audio = repaired_copy(audio, emit)?;
    // Made in a folder of its own beside the final place, and moved there when
    // it is complete. The folder is deleted when it goes out of scope.
    let folder = output.parent().filter(|folder| *folder != Path::new(""));
    let unfinished = tempfile::Builder::new()
        .prefix(".streamstitch-")
        .tempdir_in(folder.unwrap_or(Path::new(".")))?;
    // ffmpeg goes by the extension.
    let new_output = unfinished
        .path()
        .join(output.file_name().unwrap_or_default());
    let args = ffmpeg_arguments(
        new_video.as_ref().map_or(video, |file| file.path()),
        new_audio.as_ref().map_or(audio, |file| file.path()),
        &new_output,
    );

    let mut reason = Reason::default();
    let code = process::run(ffmpeg, &args, cancel, &mut |source, line| {
        if source == Source::Stderr {
            reason.read(&line);
        }
        emit(JobEvent::Log(line));
    })?;
    if code != 0 {
        let reason = reason.text().unwrap_or(format!("exit code {code}"));
        let text = format!("FFmpeg could not join them: {reason}");
        return Err(AppError::Other(text));
    }
    std::fs::rename(&new_output, output)?;
    Ok(Saved {
        path: output.to_path_buf(),
        size: size_of(output),
        files: 1,
        already_there: false,
        repaired: new_video.is_some() || new_audio.is_some(),
    })
}

/// Why ffmpeg failed. Its last lines only say that it did.
#[derive(Default)]
struct Reason {
    first_problem: Option<String>,
    last_line: Option<String>,
}

impl Reason {
    fn read(&mut self, line: &str) {
        // Without the part of ffmpeg that speaks: `[mp4 @ 0x7f…] `.
        let line = match line.trim().split_once("] ") {
            Some((part, text)) if part.starts_with('[') => text.trim(),
            _ => line.trim(),
        };
        // It first tells about the files, whose names can say anything.
        let is_about_a_file = ["Input #", "Output #"].iter().any(|s| line.starts_with(s));
        if line.is_empty() || is_about_a_file || line.contains(" : ") {
            return;
        }
        const SIGNS: [&str; 7] = [
            "error",
            "could not",
            "invalid",
            "no such",
            "not currently supported",
            "matches no streams",
            "no space",
        ];
        let lower = line.to_lowercase();
        if self.first_problem.is_none() && SIGNS.iter().any(|sign| lower.contains(sign)) {
            self.first_problem = Some(line.into());
        }
        self.last_line = Some(line.into());
    }

    fn text(self) -> Option<String> {
        self.first_problem.or(self.last_line)
    }
}

fn repaired_copy(file: &Path, emit: EmitJob) -> Result<Option<NamedTempFile>, AppError> {
    let copy = fix_m4s_to_tempfile(file).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => AppError::FileNotFound(file.display().to_string()),
        _ => AppError::Io(error),
    })?;
    if copy.is_some() {
        let text = format!("Repaired the header of {}", file.display());
        emit(JobEvent::Log(text));
    }
    Ok(copy)
}

/// Copies both streams into `output`.
fn ffmpeg_arguments(video: &Path, audio: &Path, output: &Path) -> Vec<OsString> {
    let mut args = vec!["-i".into(), video.into(), "-i".into(), audio.into()];
    // Else ffmpeg may prefer the sound of the video, if it has one.
    args.extend(["-map", "0:v:0", "-map", "1:a:0"].map(Into::into));
    args.extend(["-c:v", "copy", "-c:a", "copy", "-shortest", "-y"].map(Into::into));
    args.push(output.into());
    args
}
