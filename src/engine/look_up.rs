use std::cmp::Reverse;

use serde_json::Value;

use crate::core::error::AppError;
use crate::core::process::{self, CancelToken, Source};
use crate::core::tools::Tools;
use crate::engine::ytdlp::{self, add, number, text, Errors};
use crate::engine::{AudioChoice, EmitJob, JobEvent, LinkInfo, VideoChoice};

/// Asks yt-dlp what can be saved from a link.
pub fn look_up(
    tools: &Tools,
    url: &str,
    cookie_browser: Option<&str>,
    cancel: &CancelToken,
    emit: EmitJob,
) -> Result<LinkInfo, AppError> {
    let ytdlp = tools.ytdlp.as_deref().ok_or(AppError::YtDlpNotFound)?;

    let mut args = Vec::new();
    add(&mut args, &["-J", "--flat-playlist", "--no-playlist"]);
    ytdlp::add_access(&mut args, tools, cookie_browser);
    ytdlp::add_url(&mut args, url);

    emit(JobEvent::Log(format!("Looking up: {url}")));

    let mut json = String::new();
    let mut errors = Errors::default();
    let code = process::run(ytdlp, &args, cancel, &mut |source, line| {
        if source == Source::Stderr {
            errors.read(&line);
            emit(JobEvent::Log(line));
        } else if line.starts_with('{') {
            json = line;
        }
    })?;
    errors.into_result(code)?;

    let data = ytdlp::parse_json(&json)
        .ok_or_else(|| AppError::Other("yt-dlp gave no details about this link.".to_string()))?;
    read_info(&data, url)
}

fn read_info(data: &Value, url: &str) -> Result<LinkInfo, AppError> {
    if data["_type"] == "playlist" || data["entries"].is_array() {
        return Err(AppError::Other(
            "This link is a playlist. Choose works with one video, Save gets them all.".to_string(),
        ));
    }

    let duration = data["duration"].as_f64();
    let formats = data["formats"].as_array().map_or(&[][..], Vec::as_slice);
    let mut videos: Vec<VideoChoice> = Vec::new();
    let mut audios: Vec<AudioChoice> = Vec::new();
    // They go from worst to best.
    for format in formats.iter().rev() {
        let Some(id) = text(&format["format_id"]) else {
            continue;
        };
        // As in yt-dlp, a codec that is not known may be there. Storyboards
        // have `none` twice.
        let has_video = format["vcodec"] != "none";
        let has_audio = format["acodec"] != "none";
        let size = size(format, duration);
        if has_video {
            videos.push(VideoChoice {
                id,
                height: number(&format["height"]).map(|height| height as u32),
                size,
                has_audio,
                extension: text(&format["ext"]),
            });
        } else if has_audio {
            let language = text(&format["language"]);
            if audios.iter().all(|audio| audio.language != language) {
                audios.push(AudioChoice { id, language, size });
            }
        }
    }

    // Without a sound to add, a video that has its own is better.
    let with_audio_first = audios.is_empty();
    // The sort is stable: within these, the best stays first. No height is last.
    videos.sort_by_key(|video| (Reverse(video.height), video.has_audio != with_audio_first));
    videos.dedup_by_key(|video| video.height);

    if videos.is_empty() && audios.is_empty() {
        let text = "There is nothing to save at this link.";
        return Err(AppError::Other(text.to_string()));
    }
    Ok(LinkInfo {
        title: text(&data["title"]).unwrap_or_else(|| url.to_string()),
        duration,
        videos,
        audios,
    })
}

fn size(format: &Value, duration: Option<f64>) -> Option<u64> {
    let known = |key: &str| number(&format[key]).filter(|size| *size > 0);
    known("filesize")
        .or_else(|| known("filesize_approx"))
        .or_else(|| {
            // In kbit/s.
            let bytes_per_second = format["tbr"].as_f64()? * 1000.0 / 8.0;
            Some((bytes_per_second * duration?) as u64).filter(|size| *size > 0)
        })
}
