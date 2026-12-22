use std::ffi::OsString;

use crate::core::error::AppError;
use crate::core::process::{self, CancelToken, Source};
use crate::core::tools::Tools;
use crate::engine::ytdlp::{self, add};
use crate::engine::{Emit, Event};

#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub url: String,
    pub output_dir: String,
    /// `best` or a maximum height such as `1080`.
    pub quality: String,
    /// `mp4`, `mkv` or `mp3`.
    pub format: String,
    pub cookie_browser: Option<String>,
}

pub fn download(
    tools: &Tools,
    options: &DownloadOptions,
    cancel: &CancelToken,
    emit: Emit,
) -> Result<(), AppError> {
    let ytdlp = tools.ytdlp.as_deref().ok_or(AppError::YtDlpNotFound)?;

    emit(Event::Log(format!("Downloading from: {}", options.url)));

    let args = arguments(tools, options);
    let code = process::run(ytdlp, &args, cancel, &mut |source, line| {
        if source == Source::Stdout {
            if let Some((percent, eta)) = parse_progress(&line) {
                emit(Event::DownloadProgress { percent, eta });
            }
        }
        emit(Event::Log(line));
    })?;

    if code != 0 {
        return Err(AppError::ProcessFailed(
            code,
            "yt-dlp exited with an error".to_string(),
        ));
    }
    Ok(())
}

fn arguments(tools: &Tools, options: &DownloadOptions) -> Vec<OsString> {
    let mut args = Vec::new();
    let folder = options.output_dir.replace('\\', "/");
    add(&mut args, &["-o", &format!("{folder}/%(title)s.%(ext)s")]);

    let height = Some(options.quality.as_str()).filter(|quality| *quality != "best");
    ytdlp::add_usual_format(&mut args, &options.format, height);
    ytdlp::add_access(&mut args, tools, options.cookie_browser.as_deref());
    add(&mut args, &["--no-playlist", "--progress", "--newline"]);
    ytdlp::add_url(&mut args, &options.url);
    args
}

/// Reads a line such as `[download]  45.2% of 128.50MiB at 12.3MiB/s ETA 00:05`.
fn parse_progress(line: &str) -> Option<(f64, String)> {
    if !line.contains("ETA") && !line.contains("at") {
        return None;
    }
    let percent = line
        .split_whitespace()
        .find(|word| word.ends_with('%'))?
        .trim_end_matches('%')
        .parse()
        .ok()?;
    let eta = line.split("ETA").nth(1).unwrap_or_default().trim();
    Some((percent, eta.to_string()))
}

#[cfg(test)]
mod tests {
    use super::parse_progress;

    #[test]
    fn parses_ytdlp_progress() {
        let parse = |line| parse_progress(line);
        assert_eq!(
            parse("[download]  45.2% of 128.50MiB at 12.3MiB/s ETA 00:05"),
            Some((45.2, "00:05".to_string()))
        );
        assert_eq!(
            parse("[download] 100% of 128.50MiB in 00:00:10 at 12.3MiB/s"),
            Some((100.0, String::new()))
        );
        assert_eq!(parse("[download] Unknown % of 1MiB at 1MiB/s"), None);
        assert_eq!(parse("[download] 45.2% done"), None);
        assert_eq!(parse("[info] Writing data"), None);
    }
}
